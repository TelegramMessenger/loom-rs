use std::collections::HashSet;
use std::rc::Rc;

use super::super::checked::{self, AppName, CodeKind, EventId, LocalId, LocalKind, Type};
use super::super::files::Files;
use super::super::keys::{HELD, KEYS, MOD};
use super::super::lexer::{Lexer, TokenKind};
use super::super::place::Place;
use super::super::syntax::{
    self as tree, ArgumentValue, BlockBody, Declaration, ExprKind, Member, Name, Piece, Stands as Beside, View,
};
use super::super::table::{self, Argument, Default as Otherwise, Entry, Form, Holds, Kind, OVERLAP};
use super::super::types::{PLAIN, Ties};
use super::super::{CONVERTED, Options};
use super::call::{Arg, Candidate, Offered, Stands, Takes, extern_path};
use super::expr::{Path, bodies};
use super::modifier::{Sides, is_side};
use super::statement::{CHANGES, change_takes, way_to};
use super::view::{Root, for_every_view};
use super::world::{Meaning, NAMESPACES, Parameter, TypeShape, World};
use super::{Acts, Checker};

const VALUE_WORDS: [&str; 4] = ["true", "false", "nil", "switch"];
const ACTION_WORDS: [&str; 14] = [
    "let",
    "var",
    "if",
    "for",
    "switch",
    "emit",
    "return",
    "try",
    "await",
    "after",
    "every",
    "debounce",
    "throttle",
    "withAnimation",
];
const VIEW_WORDS: [&str; 6] = ["if", "for", "switch", "let", "slot", "content"];
const MEMBER_WORDS: [&str; 7] = ["state", "event", "func", "public", "on", "exclusive", "latest"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    View,
    Component,
    Modifier,
    Function,
    Value,
    Field,
    Case,
    Type,
    Argument,
    Slot,
    Event,
    Space,
    Word,
    Text,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub name: String,
    pub what: What,
    pub signature: String,
    pub says: String,
    pub place: Option<Place>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    pub items: Vec<Item>,
    pub is_app_text: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Value,
    Alone,
    From,
    Await,
    Together,
}

impl From<Stands> for Role {
    fn from(stands: Stands) -> Role {
        match stands {
            Stands::InAnExpression => Role::Value,
            Stands::Alone => Role::Alone,
            Stands::AfterFrom => Role::From,
            Stands::AfterAwait => Role::Await,
        }
    }
}

pub enum Spot {
    Names(Vec<LocalId>, Role),
    Of { ty: Type, stands: Role, changes: bool },
    Space(&'static str, Role),
    File(u32, Role),
    Library(usize, Role),
    OfType(usize),
    Choices,
    Views(&'static [&'static str]),
    ViewsOf(u32),
    Modifiers(Vec<Root>),
    Slots,
    Labels,
    Targets(Vec<LocalId>),
    Fields(Type),
    Cases(Type),
    Events(usize),
    Ids,
    Keys,
    Strings,
}

pub struct Asked {
    place: Place,
    spot: Option<Spot>,
    file: u32,
    component: Option<usize>,
    wanted: Vec<Type>,
    labels: Vec<Item>,
    heard: Vec<(Rc<str>, EventId)>,
    slots: Vec<checked::Slot>,
    filled: Option<usize>,
    heads: Vec<Item>,
    is_called: bool,
    is_only_label: bool,
    sides: Option<Sides>,
}

pub fn ask(source: &str, options: &Options, start: u32, end: u32) -> (Files, Answer) {
    let mut mistakes = Vec::new();
    let files = Files::load(source, options, &mut mistakes);
    if files.all.is_empty() {
        return (files, Answer::default());
    }
    let place = Place { file: 0, start, end };
    let world = World::asked(&files, Some(place), &mut mistakes);
    let mut checker = Checker::new(&files, &world, Vec::new(), None);
    checker.ask = Some(Box::new(Asked {
        place,
        spot: None,
        file: 0,
        component: None,
        wanted: Vec::new(),
        labels: Vec::new(),
        heard: Vec::new(),
        slots: Vec::new(),
        filled: None,
        heads: Vec::new(),
        is_called: false,
        is_only_label: false,
        sides: None,
    }));
    checker.everything();
    let answer = checker.answered();
    (files, answer)
}

impl Answer {
    pub fn about(&self, word: &str) -> Option<&Item> {
        let known = || self.items.iter().filter(|item| item.name == word);
        known().find(|item| item.what != What::Argument).or_else(|| known().next())
    }
}

fn is_word(e: &tree::Expr) -> bool {
    matches!(e.kind, ExprKind::Name(_))
}

pub fn dots_of(e: &tree::Expr) -> Vec<(&str, Place)> {
    fn inside<'e>(all: &mut dyn Iterator<Item = &'e tree::Expr>) -> Vec<(&'e str, Place)> {
        all.flat_map(dots_of).collect()
    }
    match &e.kind {
        ExprKind::Choose { then, otherwise, .. } => inside(&mut [&**then, &**otherwise].into_iter()),
        ExprKind::Switch(switch) => inside(&mut bodies(switch)),
        _ => dot_of(e).into_iter().collect(),
    }
}

fn dot_of(e: &tree::Expr) -> Option<(&str, Place)> {
    match &e.kind {
        ExprKind::Dot(name) => Some((name, e.place)),
        ExprKind::Call { of, .. } => match &of.kind {
            ExprKind::Dot(name) => Some((name, of.place)),
            _ => None,
        },
        _ => None,
    }
}

impl<'a> Checker<'a> {
    pub fn is_asked(&self, place: Place) -> bool {
        self.ask.as_ref().is_some_and(|ask| ask.place == place)
    }

    fn is_asked_within(&self, place: Place) -> bool {
        self.ask.as_ref().is_some_and(|ask| contains(place, ask.place))
    }

    pub fn spot(&mut self, spot: Spot) {
        let (file, component) = (self.file, self.component);
        self.is_asked_in_action = self.acts == Acts::Yes;
        if let Some(ask) = &mut self.ask {
            (ask.spot, ask.file, ask.component) = (Some(spot), file, component);
        }
    }

    fn wants<'t>(&mut self, types: impl IntoIterator<Item = &'t Type>) {
        let Some(ask) = &mut self.ask else { return };
        for ty in types {
            if !ask.wanted.contains(ty) {
                ask.wanted.push(ty.clone());
            }
        }
    }

    pub fn asked_name(&mut self, place: Place, stands: Role) -> bool {
        let is_asked = self.is_asked_within(place);
        if is_asked {
            self.spot(Spot::Names(self.names.nearest(), stands));
        }
        is_asked
    }

    pub fn asked_side(&mut self, place: Place) {
        let (is_asked, sides) = (self.is_asked_within(place), self.sides);
        if let Some(ask) = self.ask.as_mut().filter(|_| is_asked) {
            ask.sides = sides;
        }
    }

    pub fn asked_function(&mut self, place: Place, stands: Role) -> bool {
        let is_asked = self.asked_name(place, stands);
        if let Some(ask) = self.ask.as_mut().filter(|_| is_asked) {
            ask.is_called = true;
        }
        is_asked
    }

    pub fn asked_value(&mut self, e: &'a tree::Expr, wanted: Option<&Type>) {
        if is_word(e) && self.asked_name(e.place, Role::Value) {
            self.wants(wanted);
        } else if dot_of(e).is_some_and(|(_, dot)| self.is_asked_within(dot)) {
            self.wants(wanted);
            self.spot(Spot::Choices);
        }
    }

    pub fn asked_member(&mut self, of: &'a tree::Expr, name: &Name, stands: Role) -> bool {
        if !self.is_asked(name.place) {
            return is_word(of) && self.asked_name(of.place, stands);
        }
        let found = match self.path(of) {
            Some(Path::Space(space)) => Spot::Space(space, stands),
            Some(Path::Meant(Meaning::File(file))) => Spot::File(file, stands),
            Some(Path::Meant(Meaning::Library(library))) => Spot::Library(library, stands),
            Some(Path::Meant(Meaning::Type(id))) => Spot::OfType(id),
            _ => {
                let first = way_to(of).and_then(|(first, _)| self.names.get(first));
                let changes = first.is_some_and(|local| is_changed(self.of_local(local).kind));
                let ty = match &of.kind {
                    ExprKind::Dot(name) => self.choice_type(name),
                    _ => self.expr(of, None).ty,
                };
                Spot::Of { ty, stands, changes }
            }
        };
        self.spot(found);
        true
    }

    fn choice_type(&self, name: &str) -> Type {
        let is_color = self.world.scopes[self.file as usize].app.contains_key(&(AppName::Color, name));
        let has_it = |shape: &&table::Shape| shape.choice(name).is_some();
        let shape = table::SHAPES.iter().find(has_it).map(|shape| shape.name);
        let shape = if is_color { Some("color") } else { shape };
        shape.and_then(Type::named).unwrap_or(Type::Wrong)
    }

    pub fn asked_call(&mut self, e: &'a tree::Expr, stands: Role) -> bool {
        let (of, is_called) = match &e.kind {
            ExprKind::Call { of, .. } => (&**of, true),
            _ => (e, false),
        };
        match &of.kind {
            ExprKind::Name(_) if is_called => self.asked_function(of.place, stands),
            ExprKind::Name(_) => self.asked_name(of.place, stands),
            ExprKind::Member { of, name, .. } => self.asked_member(of, name, stands),
            _ => false,
        }
    }

    pub fn asked_argument(&mut self, candidates: &[Candidate], args: &[Arg<'a>], ties: &Ties) {
        let Some(at) = args.iter().position(|arg| self.is_argument_asked(arg)) else { return };
        let arg = args[at];
        let is_label = arg.label.is_some_and(|label| self.is_asked(label.place));
        let is_given = |takes: &Takes| {
            let named = |arg: &Arg| arg.label.is_some_and(|label| label.text == takes.name);
            args.iter().enumerate().any(|(i, arg)| i != at && named(arg))
        };
        let before = args[..at].iter().filter(|arg| arg.label.is_none()).count();
        let takes_others = |candidate: &&Candidate| {
            let others = args.iter().enumerate().filter(|(i, _)| *i != at).filter_map(|(_, arg)| arg.label);
            let takes = |label: &Name| candidate.takes.iter().any(|one| one.name == label.text);
            others.into_iter().all(takes)
        };
        let mut fitting: Vec<&Candidate> = candidates.iter().filter(takes_others).collect();
        if fitting.is_empty() {
            fitting.extend(candidates);
        }
        let mut labels: Vec<Item> = Vec::new();
        let mut wanted = Vec::new();
        for candidate in fitting {
            let free = || candidate.takes.iter().filter(|takes| !is_given(takes));
            let own = match arg.label.filter(|_| !is_label) {
                Some(label) => free().find(|takes| takes.name == label.text),
                None => free().filter(|takes| !takes.labelled).nth(before),
            };
            let filled = |ty: &Type| ties.filled(ty).unwrap_or_else(|| ty.clone());
            wanted.extend(own.iter().flat_map(|takes| takes.types.iter().map(filled)));
            if arg.label.is_some() && !is_label {
                continue;
            }
            let later = free().filter(|takes| !takes.labelled).skip(before);
            let named = free().filter(|takes| takes.labelled).chain(later.filter(|takes| takes.by_name || is_label));
            for takes in named {
                if !labels.iter().any(|known| known.name == takes.name) {
                    let signature = self.takes_told(takes);
                    labels.push(Item { place: takes.place, ..item(takes.name, What::Argument, signature) });
                }
            }
        }
        self.wants(&wanted);
        let is_word = is_label || matches!(arg.value, Offered::Value(e) if is_word(e));
        let has_room = |candidate: &Candidate| {
            let mut places = candidate.takes.iter().filter(|takes| !takes.labelled);
            places.nth(before).is_some() || candidate.takes.iter().any(|takes| takes.many)
        };
        let is_only_label = arg.label.is_none() && !candidates.iter().any(has_room);
        if let Some(ask) = &mut self.ask {
            ask.labels = if is_word { labels } else { Vec::new() };
            ask.is_only_label = is_only_label;
        }
        if is_label {
            self.spot(Spot::Labels);
        }
    }

    fn is_argument_asked(&self, arg: &Arg) -> bool {
        arg.label.is_some_and(|label| self.is_asked(label.place))
            || match arg.value {
                Offered::Value(e) => {
                    is_word(e) && self.is_asked_within(e.place)
                        || dots_of(e).into_iter().any(|(_, place)| self.is_asked_within(place))
                }
                Offered::Binding(target) => self.is_asked(target.name.place),
            }
    }

    pub fn asked_calls(&mut self, args: &[Arg<'a>]) {
        for arg in args {
            if let Offered::Value(call) = arg.value {
                self.asked_call(call, Role::Together);
            }
        }
    }

    pub fn asked_unfinished(
        &mut self,
        entry: &'static Entry,
        shown: &str,
        forms: &[(usize, &'static Form)],
        modifier: &'a tree::Modifier,
    ) {
        let holds_actions = |form: &Form| form.block.is_some_and(|block| block.holds == Holds::Actions);
        let is_action = forms.iter().any(|(_, form)| holds_actions(form));
        let (_, args) = self.overlapping(is_action, &modifier.arguments);
        self.asked_text(entry.name, &args);
        if is_action {
            self.asked_overlap(&modifier.arguments);
        }
        let known = forms.iter();
        let candidates = known.map(|(number, form)| Candidate { form: *number, takes: Takes::all(form) }).collect();
        self.matched(shown, candidates, &args, Ties::default(), modifier.name.place);
        self.asked_inside(&[], modifier.block.as_ref());
    }

    pub fn asked_unknown(&mut self, call: &'a tree::ViewCall) {
        self.asked_inside(&call.arguments, call.block.as_ref());
        for modifier in &call.modifiers {
            self.asked_inside(&modifier.arguments, modifier.block.as_ref());
        }
    }

    pub fn asked_inside(&mut self, arguments: &'a [tree::Argument], block: Option<&'a tree::Block>) {
        if self.ask.is_none() {
            return;
        }
        self.look_at(&Arg::all(arguments));
        let Some(block) = block else { return };
        let gives = vec![None; block.names.len()];
        self.with_names("", &block.names, &gives, |checker| match &block.body {
            BlockBody::Views(views) => drop(checker.views_apart(views)),
            BlockBody::Actions(statements) => drop(checker.apart(statements)),
        });
    }

    pub fn asked_overlap(&mut self, arguments: &[tree::Argument]) {
        if self.ask.is_none() {
            return;
        }
        let is_label = arguments.iter().any(|arg| arg.label.as_ref().is_some_and(|label| self.is_asked(label.place)));
        let is_value = |arg: &&tree::Argument| match &arg.value {
            ArgumentValue::Value(e) => is_word(e) && self.is_asked(e.place),
            ArgumentValue::Binding(_) => false,
        };
        let value = arguments.iter().find(is_value);
        if !is_label && value.is_none() {
            return;
        }
        if let Some(label) = value.filter(|_| !is_label).and_then(|arg| arg.label.as_ref()) {
            let is_overlap = OVERLAP.iter().any(|one| one.name == label.text);
            if let Some(ask) = self.ask.as_mut().filter(|_| is_overlap) {
                ask.heads.push(word("true"));
            }
            return;
        }
        let labels = OVERLAP.iter().map(|one| {
            let says = table::word(one.name).map_or("", |word| word.says).to_owned();
            Item { says, ..item(one.name, What::Argument, argument_told(one)) }
        });
        if let Some(ask) = &mut self.ask {
            ask.heads.extend(labels);
        }
        if is_label {
            self.spot(Spot::Labels);
        }
    }

    pub fn asked_text(&mut self, of: &str, args: &[Arg]) {
        let Some(Arg { value: Offered::Value(tree::Expr { kind: ExprKind::Text(_), place }), .. }) = args.first()
        else {
            return;
        };
        let found = match of {
            "l10n" => Spot::Strings,
            "scroll.to" | "ui.focus" => Spot::Ids,
            "onKey" => Spot::Keys,
            _ => return,
        };
        if self.is_asked(*place) {
            self.spot(found);
        }
    }

    pub fn asked_view(&mut self, call: &tree::ViewCall) {
        let is_library = call.library.as_ref().is_some_and(|library| self.is_asked(library.place));
        if !is_library && !self.is_asked(call.name.place) {
            return;
        }
        let of = call.library.as_ref().filter(|_| !is_library);
        let found = match of.map(|library| self.world.meaning(self.file, &library.text)) {
            Some(Some(Meaning::File(file))) => Spot::ViewsOf(file),
            Some(_) => return,
            None => Spot::Views(self.held_only()),
        };
        self.spot(found);
    }

    pub fn asked_slot(&mut self, component: usize, view: &tree::View, known: &[checked::Slot]) {
        let (name, is_fill) = match view {
            View::Fill(fill) => (&fill.name, true),
            View::Call(call) => (&call.name, false),
            _ => return,
        };
        if !self.is_asked(name.place) {
            return;
        }
        if is_fill {
            self.spot(Spot::Slots);
        }
        if let Some(ask) = &mut self.ask {
            (ask.slots, ask.filled) = (known.to_vec(), Some(component));
        }
    }

    pub fn asked_event(&mut self, modifiers: &[tree::Modifier], names: &[(Rc<str>, EventId)]) {
        if !modifiers.iter().any(|modifier| self.is_asked(modifier.name.place)) {
            return;
        }
        self.spot(Spot::Modifiers(Vec::new()));
        if let Some(ask) = &mut self.ask {
            ask.heard = names.to_vec();
        }
    }

    pub fn asked_modifier(&mut self, roots: &[Root], modifiers: &[&tree::Modifier]) {
        if modifiers.iter().any(|modifier| self.is_asked(modifier.name.place)) {
            self.spot(Spot::Modifiers(roots.to_vec()));
        }
    }

    pub fn asked_target(&mut self, place: Place) {
        if self.is_asked(place) {
            self.spot(Spot::Targets(self.names.nearest()));
        }
    }
}

pub fn contains(whole: Place, place: Place) -> bool {
    whole.file == place.file && whole.start <= place.start && place.end <= whole.end
}

fn is_changed(kind: LocalKind) -> bool {
    matches!(kind, LocalKind::State | LocalKind::Binding | LocalKind::Var)
}

fn item(name: impl Into<String>, what: What, signature: impl Into<String>) -> Item {
    Item { name: name.into(), what, signature: signature.into(), says: String::new(), place: None }
}

fn word(name: &str) -> Item {
    let says = table::word(name).map_or("", |word| word.says);
    Item { says: says.to_owned(), ..item(name, What::Word, "") }
}

fn argument_told(argument: &Argument) -> String {
    let sign = if argument.binding == table::Binding::Always { "$" } else { "" };
    let told = format!("{sign}{}: {}", argument.name, argument.types);
    match argument.default {
        Otherwise::Needed => told,
        Otherwise::None => format!("[{told}]"),
        Otherwise::Value(value) => format!("{told} = {value}"),
    }
}

fn fields_of(shape: &table::Shape) -> String {
    let fields: Vec<String> = shape.fields().iter().map(argument_told).collect();
    if fields.is_empty() { String::new() } else { format!("{}({})", shape.name, fields.join(", ")) }
}

fn form_told(name: &str, form: &Form) -> String {
    let arguments = form.arguments.iter().map(argument_told);
    let arguments = arguments.collect::<Vec<_>>().join(", ");
    let mut told = if arguments.is_empty() && form.block.is_some_and(|block| block.needed) {
        name.to_owned()
    } else {
        format!("{name}({arguments})")
    };
    if let Some(block) = form.block {
        let gives: Vec<String> = block.gives.iter().map(|(name, ty)| format!("{name}: {ty}")).collect();
        let gives = if gives.is_empty() { String::new() } else { format!("{} => ", gives.join(", ")) };
        told += &format!(" {{ {gives}… }}");
        if block.holds == Holds::Views && !block.needed {
            told = told.replacen(" {", " [{", 1) + "]";
        }
    }
    if !form.result.is_empty() {
        told += &format!(" -> {}", form.result);
    }
    told
}

fn entry_told(entry: &Entry, what: What, name: &str, fits: impl Fn(&Form) -> bool) -> Item {
    let sign = if what == What::Modifier { "." } else { "" };
    let shown = format!("{sign}{}", entry.name);
    let forms = entry.forms.iter().filter(|form| fits(form));
    let mut told: Vec<String> = Vec::new();
    for form in forms.map(|form| form_told(&shown, form)) {
        if !told.contains(&form) {
            told.push(form);
        }
    }
    Item { says: entry.says.to_owned(), ..item(name, what, told.join("\n")) }
}

fn is_right(kind: Kind, stands: Role) -> bool {
    match stands {
        Role::Value => kind == Kind::Function,
        Role::Alone => matches!(kind, Kind::Action | Kind::Function),
        Role::From => kind == Kind::Source,
        Role::Await | Role::Together => kind == Kind::Async,
    }
}

fn is_right_code(kind: CodeKind, stands: Role) -> bool {
    match stands {
        Role::Value => kind == CodeKind::Function,
        Role::Alone => matches!(kind, CodeKind::Action | CodeKind::Function),
        Role::From => kind == CodeKind::Source,
        Role::Await | Role::Together => kind == CodeKind::Async,
    }
}

fn in_space(space: &str, stands: Role) -> impl Iterator<Item = (&'static Entry, &'static str)> {
    table::FUNCTIONS
        .iter()
        .filter(move |entry| is_right(entry.kind, stands))
        .filter_map(move |entry| Some((entry, entry.name.strip_prefix(space)?.strip_prefix('.')?)))
}

struct Listed {
    all: Vec<(u8, Item)>,
}

impl Listed {
    fn add(&mut self, rank: u8, item: Item) {
        self.all.push((rank, item));
    }

    fn items(mut self) -> Vec<Item> {
        self.all.sort_by_key(|(rank, _)| *rank);
        let mut seen = HashSet::new();
        self.all.retain(|(_, item)| seen.insert((item.name.clone(), item.what == What::Argument)));
        self.all.into_iter().map(|(_, item)| item).collect()
    }
}

const FITTING: u8 = 2;
const LOCAL: u8 = 3;
const DECLARED: u8 = 4;
const BUILT_IN: u8 = 5;
const WORD: u8 = 6;

impl Checker<'_> {
    fn answered(&mut self) -> Answer {
        let Some(ask) = self.ask.take() else { return Answer::default() };
        let mut listed = Listed { all: Vec::new() };
        let mut is_app_text = false;
        ask.heads.iter().for_each(|label| listed.add(0, label.clone()));
        if let Some(of) = self.world.asked_type.get() {
            self.types_told(of, &ask, &mut listed);
            return Answer { items: listed.items(), is_app_text };
        }
        match &ask.spot {
            None => {
                self.declared_told(ask.place, &mut listed);
                if listed.all.is_empty() {
                    self.word_told(ask.place, &mut listed);
                }
            }
            Some(Spot::Names(locals, stands)) if ask.is_only_label => {
                let mut named = Listed { all: Vec::new() };
                self.names_told(locals, *stands, &ask, &mut named);
                named.all.retain(|(_, item)| self.is_written(ask.place, &item.name));
                ask.labels.iter().for_each(|label| listed.add(0, label.clone()));
                listed.all.extend(named.all);
            }
            Some(Spot::Names(locals, stands)) => {
                let rank = if ask.wanted.is_empty() { 0 } else { LOCAL };
                ask.labels.iter().for_each(|label| listed.add(rank, label.clone()));
                if *stands == Role::Value {
                    for ty in &ask.wanted {
                        for one in self.choices_told(&ask, ty) {
                            listed.add(1, Item { name: format!(".{}", one.name), ..one });
                        }
                    }
                }
                self.names_told(locals, *stands, &ask, &mut listed);
            }
            Some(Spot::Of { ty, stands, changes }) => {
                self.fields_told(ty, &ask, &mut listed);
                if *changes && *stands == Role::Alone {
                    self.changes_told(ty, &mut listed);
                }
                self.functions_of(ty, *stands, &ask, &mut listed);
            }
            Some(Spot::Space("env", _)) => {
                for value in table::ENVIRONMENT {
                    let signature = format!("env.{}: {}", value.name, value.ty);
                    listed.add(0, Item { says: value.says.into(), ..item(value.name, What::Value, signature) });
                }
                for name in self.world.environment_names(ask.file) {
                    let id = self.world.scopes[ask.file as usize].environment[name];
                    listed.add(0, self.environment_item(id));
                }
            }
            Some(Spot::Space(space, stands)) => {
                for (entry, name) in in_space(space, *stands) {
                    listed.add(0, entry_told(entry, What::Function, name, |_| true));
                }
            }
            Some(Spot::File(file, stands)) => {
                let scope = &self.world.scopes[*file as usize];
                let mut names: Vec<(&str, Meaning)> =
                    scope.own.iter().map(|(name, declared)| (*name, declared.meaning)).collect();
                names.sort_unstable_by_key(|(name, _)| *name);
                for (name, meaning) in names {
                    if let Some((item, _)) = self.meaning_told(name, meaning, *stands) {
                        listed.add(0, item);
                    }
                }
            }
            Some(Spot::Library(library, stands)) => {
                let mut names: Vec<(&str, Meaning)> =
                    self.world.libraries[*library].iter().map(|(name, meaning)| (*name, *meaning)).collect();
                names.sort_unstable_by_key(|(name, _)| *name);
                for (name, meaning) in names {
                    if let Some((item, _)) = self.meaning_told(name, meaning, *stands) {
                        listed.add(0, item);
                    }
                }
            }
            Some(Spot::OfType(id)) => {
                if let TypeShape::Enum(cases) = &self.world.types[*id].shape
                    && cases.iter().all(|(_, holds)| holds.is_none())
                {
                    let of = &self.world.types[*id].name.text;
                    listed.add(0, item("allCases", What::Field, format!("{of}.allCases: [{of}]")));
                }
            }
            Some(Spot::Choices) => {
                for ty in &ask.wanted {
                    self.choices_told(&ask, ty).into_iter().for_each(|one| listed.add(0, one));
                }
            }
            Some(Spot::Cases(ty)) => self.choices_told(&ask, ty).into_iter().for_each(|one| listed.add(0, one)),
            Some(Spot::Fields(ty)) => self.fields_told(ty, &ask, &mut listed),
            Some(Spot::Views(only)) => self.views_told(only, &ask, &mut listed),
            Some(Spot::ViewsOf(file)) => {
                let scope = &self.world.scopes[*file as usize];
                let mut all: Vec<usize> = scope
                    .own
                    .values()
                    .filter_map(|declared| match declared.meaning {
                        Meaning::Component(id) => Some(id),
                        _ => None,
                    })
                    .collect();
                all.sort_unstable();
                all.into_iter().for_each(|id| listed.add(0, self.component_told(id)));
            }
            Some(Spot::Slots) => self.slots_told(&ask, &mut listed),
            Some(Spot::Labels) => ask.labels.iter().for_each(|label| listed.add(0, label.clone())),
            Some(Spot::Modifiers(roots)) => self.modifiers_told(roots, &ask, &mut listed),
            Some(Spot::Targets(locals)) => {
                for local in locals.iter().filter_map(|id| self.locals.get(id.0 as usize)) {
                    if is_changed(local.kind) {
                        let is_fitting = ask.wanted.iter().any(|ty| fits(&local.ty, ty));
                        listed.add(if is_fitting { FITTING } else { LOCAL }, self.local_told(local));
                    }
                }
            }
            Some(Spot::Events(component)) => {
                for (name, id) in &self.world.components[*component].events {
                    listed.add(0, self.event_told(&name.text, *id, Some(name.place)));
                }
            }
            Some(Spot::Ids) => {
                self.ids().into_iter().for_each(|(id, place)| {
                    listed.add(0, Item { place: Some(place), ..item(id, What::Text, "") });
                });
            }
            Some(Spot::Keys) => {
                let held = [MOD].into_iter().chain(HELD.iter().map(|(name, _)| *name)).map(|name| format!("{name}+"));
                let keys = KEYS.iter().map(|(name, _)| (*name).to_owned());
                keys.chain(held).for_each(|name| listed.add(0, item(name, What::Text, "")));
            }
            Some(Spot::Strings) => {
                is_app_text = true;
                for (name, place) in self.app_names_at(ask.file, AppName::String) {
                    listed.add(0, self.app_name_told(AppName::String, &name, place));
                }
            }
        }
        Answer { items: listed.items(), is_app_text }
    }

    fn parameters_told(&self, all: &[Parameter]) -> String {
        let told = all.iter().map(|parameter| {
            let sign = if parameter.binding { "$" } else { "" };
            let told = format!("{sign}{}: {}", parameter.name.text, self.world.written(&parameter.ty));
            match parameter.default {
                Some(default) => format!("{told} = {}", self.written(default.place).trim()),
                None => told,
            }
        });
        told.collect::<Vec<_>>().join(", ")
    }

    fn takes_told(&self, takes: &Takes) -> String {
        let mut types: Vec<String> = Vec::new();
        for ty in takes.types.iter() {
            let ty = self.world.written(ty);
            if !types.contains(&ty) {
                types.push(ty);
            }
        }
        format!("{}: {}", takes.name, types.join(" | "))
    }

    fn comment_above(&self, place: Place) -> String {
        let Some(file) = self.files.get(place.file) else { return String::new() };
        let above = file.tree.comments.iter();
        let above = above.filter(|one| one.stands == Beside::Above && one.beside.start == place.start);
        let above = above.filter(|one| one.text.trim_end() != CONVERTED);
        let lines: Vec<String> = above
            .flat_map(|one| one.text.lines())
            .map(|line| line.trim().trim_start_matches(['/', '*']).trim_end_matches("*/").trim().to_owned())
            .collect();
        lines.join("\n").trim().to_owned()
    }

    fn named_told(&self, what: What, name: &Name, whole: Place, signature: String) -> Item {
        let says = self.comment_above(whole);
        Item { says, place: Some(name.place), ..item(&name.text, what, signature) }
    }

    fn local_told(&self, local: &checked::Local) -> Item {
        let word = match local.kind {
            LocalKind::State => "state ",
            LocalKind::Let => "let ",
            LocalKind::Var => "var ",
            LocalKind::Binding => "$",
            _ => "",
        };
        let ty = match &local.ty {
            Type::Wrong => String::new(),
            ty => format!(": {}", self.world.written(ty)),
        };
        let members = self.world.components.iter().flat_map(|item| &item.tree.members);
        let mut says = members
            .filter(|member| match member {
                Member::State(state) => state.name.place == local.place,
                Member::Let(one) => one.name.place == local.place,
                _ => false,
            })
            .map(|member| self.comment_above(member.place()));
        let signature = format!("{word}{}{ty}", local.name);
        Item {
            says: says.next().unwrap_or_default(),
            place: Some(local.place),
            ..item(&local.name, What::Value, signature)
        }
    }

    fn function_told(&self, id: usize) -> (Item, Type) {
        let one = &self.world.functions[id];
        let result = match (&one.result, &self.functions[id]) {
            (Some(ty), _) => ty.clone(),
            (None, Some(function)) if one.is_value => function.result.clone(),
            _ => Type::Nil,
        };
        let gives = match &result {
            Type::Nil | Type::Wrong => String::new(),
            ty => format!(" -> {}", self.world.written(ty)),
        };
        let word = if one.tree.public { "public func" } else { "func" };
        let parameters = self.parameters_told(&one.parameters);
        let signature = format!("{word} {}({parameters}){gives}", one.tree.name.text);
        (self.named_told(What::Function, &one.tree.name, one.tree.place, signature), result)
    }

    fn environment_item(&self, id: usize) -> Item {
        let one = &self.world.environments[id];
        let name = &one.tree.name;
        let signature = format!("env.{}: {}", name.text, self.world.written(&one.ty));
        self.named_told(What::Value, name, one.tree.place, signature)
    }

    fn component_told(&self, id: usize) -> Item {
        let one = &self.world.components[id];
        let parameters = self.parameters_told(&one.parameters);
        let parameters = if parameters.is_empty() { parameters } else { format!("({parameters})") };
        let signature = format!("component {}{parameters}", one.tree.name.text);
        self.named_told(What::Component, &one.tree.name, one.tree.place, signature)
    }

    fn extern_told(&self, id: usize) -> (Item, Type) {
        let one = &self.world.externs[id];
        let result = one.result.clone().unwrap_or(Type::Nil);
        let gives = one.result.as_ref().map_or_else(String::new, |ty| format!(" -> {}", self.world.written(ty)));
        let path = extern_path(one.library, &one.name.text);
        let signature = format!("extern {} {path}({}){gives}", one.kind.word(), self.parameters_told(&one.parameters));
        let what = if one.kind == CodeKind::Modifier { What::Modifier } else { What::Function };
        (self.named_told(what, one.name, one.place, signature), result)
    }

    fn type_told(&self, id: usize) -> Item {
        let one = &self.world.types[id];
        let name = &one.name.text;
        let signature = match &one.shape {
            TypeShape::Record(fields) => format!("type {name} {{ {} }}", self.parameters_told(fields)),
            TypeShape::Enum(cases) => {
                let cases = cases.iter().map(|(case, holds)| self.case_told(case, holds.as_ref()));
                format!("enum {name} {{ {} }}", cases.collect::<Vec<_>>().join(", "))
            }
        };
        self.named_told(What::Type, one.name, one.place, signature)
    }

    fn case_told(&self, case: &str, holds: Option<&Type>) -> String {
        holds.map_or_else(|| case.to_owned(), |ty| format!("{case}({})", self.world.written(ty)))
    }

    fn event_told(&self, name: &str, id: EventId, place: Option<Place>) -> Item {
        let event = &self.world.events[id.0 as usize];
        let given = event.parameters.iter().map(|(name, ty)| format!("{name}: {}", self.world.written(ty)));
        let signature = format!("event {}({})", event.name, given.collect::<Vec<_>>().join(", "));
        let says = self.comment_above(event.place);
        Item { says, place: place.or(Some(event.place)), ..item(name, What::Event, signature) }
    }

    fn meaning_told(&self, name: &str, meaning: Meaning, stands: Role) -> Option<(Item, Type)> {
        let is_value = stands == Role::Value;
        match meaning {
            Meaning::Constant(id) if is_value => {
                let one = self.world.constants[id];
                let ty = self.constants[id].as_ref().map_or(Type::Wrong, |value| value.ty.clone());
                let signature = format!("let {name}: {}", self.world.written(&ty));
                Some((self.named_told(What::Value, &one.name, one.place, signature), ty))
            }
            Meaning::Function(id) if self.is_right_function(id, stands) => Some(self.function_told(id)),
            Meaning::Extern(id) if is_right_code(self.world.externs[id].kind, stands) => Some(self.extern_told(id)),
            Meaning::Type(id) if is_value => {
                let ty = match self.world.types[id].shape {
                    TypeShape::Record(_) => Type::Declared(checked::TypeId(id as u32)),
                    TypeShape::Enum(_) => Type::Wrong,
                };
                Some((self.type_told(id), ty))
            }

            _ => None,
        }
    }

    fn is_right_function(&self, id: usize, stands: Role) -> bool {
        let one = &self.world.functions[id];
        match stands {
            Role::Value => one.is_value || self.is_asked_in_action && one.is_answered(),
            Role::Alone => !one.needs_await(),
            Role::From | Role::Together => false,
            Role::Await => one.waits,
        }
    }

    fn is_written(&self, place: Place, name: &str) -> bool {
        self.files.written(place) == name
    }

    fn member_around(&self, asked: Place) -> Option<Place> {
        let mut members = self.world.components.iter().flat_map(|one| &one.tree.members);
        members.find_map(|member| match member {
            Member::Let(one) if contains(one.place, asked) => Some(one.name.place),
            Member::State(state) if contains(state.place, asked) => Some(state.name.place),
            _ => None,
        })
    }

    fn is_beside(&self, local: &checked::Local, ask: &Asked) -> bool {
        let name: &str = &local.name;
        let own = || ask.component.iter().flat_map(|id| &self.world.components[*id].functions);
        let is_value = matches!(self.world.meaning(ask.file, name), None | Some(Meaning::Constant(_)));
        let is_built_in = table::function(name).is_some() || table::shape(name).is_some();
        let is_function = own().any(|id| self.world.functions[*id].tree.name.text == name) || !is_value || is_built_in;
        is_function && !matches!(local.ty, Type::Function(..) | Type::Wrong)
    }

    fn names_told(&self, locals: &[LocalId], stands: Role, ask: &Asked, listed: &mut Listed) {
        let rank = |ty: &Type, otherwise: u8| {
            if ask.wanted.iter().any(|wanted| fits(ty, wanted)) { FITTING } else { otherwise }
        };
        let mut seen: HashSet<&str> = HashSet::new();
        if matches!(stands, Role::Value | Role::Alone) {
            let own = self.member_around(ask.place);
            let is_there =
                |local: &&checked::Local| Some(local.place) != own || self.is_written(ask.place, &local.name);
            let is_meant = |local: &&checked::Local| !ask.is_called || !self.is_beside(local, ask);
            for local in locals.iter().filter_map(|id| self.locals.get(id.0 as usize)).filter(is_there).filter(is_meant)
            {
                seen.insert(&local.name);
                listed.add(rank(&local.ty, LOCAL), self.local_told(local));
            }
        }
        for id in ask.component.iter().flat_map(|id| &self.world.components[*id].functions) {
            let is_new = seen.insert(&self.world.functions[*id].tree.name.text);
            if is_new && self.is_right_function(*id, stands) {
                let (item, ty) = self.function_told(*id);
                listed.add(rank(&ty, LOCAL), item);
            }
        }
        for name in self.world.names_of(ask.file, |meaning| !matches!(meaning, Meaning::Refused)) {
            let Some(meaning) = self.world.meaning(ask.file, name) else { continue };
            let is_beside = ask.is_called && matches!(meaning, Meaning::Constant(_)) && table::function(name).is_some();
            if is_beside || matches!(meaning, Meaning::Component(_)) || !seen.insert(name) {
                continue;
            }
            match meaning {
                Meaning::Library(_) | Meaning::File(_) => listed.add(DECLARED, self.space_told(ask.file, name)),
                _ => {
                    if let Some((item, ty)) = self.meaning_told(name, meaning, stands) {
                        listed.add(rank(&ty, DECLARED), item);
                    }
                }
            }
        }
        let plain = |entry: &&Entry| !entry.name.contains('.');
        let right = table::FUNCTIONS.iter().filter(plain).filter(|entry| is_right(entry.kind, stands));
        for entry in right.filter(|entry| !seen.contains(entry.name)) {
            listed.add(BUILT_IN, entry_told(entry, What::Function, entry.name, |_| true));
        }
        let shapes = table::SHAPES.iter().filter(|_| stands == Role::Value);
        let shapes = shapes.filter(|shape| !seen.contains(shape.name));
        for shape in shapes.filter(|shape| !shape.fields().is_empty()) {
            let ty = Type::named(shape.name).unwrap_or(Type::Wrong);
            let told = Item { says: shape.says.to_owned(), ..item(shape.name, What::Type, fields_of(shape)) };
            listed.add(rank(&ty, BUILT_IN), told);
        }
        for space in NAMESPACES.into_iter().filter(|space| !seen.contains(space)) {
            let is_env = space == "env" && stands == Role::Value;
            if is_env || in_space(space, stands).next().is_some() {
                listed.add(BUILT_IN, item(space, What::Space, ""));
            }
        }
        let words: &[&str] = match stands {
            Role::Value => &VALUE_WORDS,
            Role::Alone => &ACTION_WORDS,
            Role::From | Role::Together => &[],
            Role::Await => &["all", "race"],
        };
        words.iter().for_each(|name| listed.add(WORD, word(name)));
        let mut members = self.world.components.iter().flat_map(|one| &one.tree.members);
        if members.any(|member| matches!(member, Member::State(state) if state.first.place == ask.place)) {
            listed.add(WORD, word("once"));
        }
    }

    fn space_told(&self, file: u32, name: &str) -> Item {
        let declared = self.world.scopes[file as usize].seen.get(name);
        let signature = match declared.map(|declared| declared.meaning) {
            Some(Meaning::File(of)) => {
                let imports = self.files.get(file).into_iter().flat_map(|file| &file.tree.imports);
                let named = imports.filter(|one| one.alias.as_ref().is_some_and(|alias| alias.text == name));
                let path = named.map(|one| one.path.as_str()).next().unwrap_or_else(|| self.files.id(of));
                format!("import {name} from \"{path}\"")
            }
            _ => format!("extern library {name}"),
        };
        Item { place: declared.map(|declared| declared.place), ..item(name, What::Space, signature) }
    }

    fn fields_told(&self, ty: &Type, ask: &Asked, listed: &mut Listed) {
        match ty.unwrapped() {
            Type::Declared(id) => {
                let TypeShape::Record(fields) = &self.world.types[id.0 as usize].shape else { return };
                for field in fields {
                    let signature = format!("{}: {}", field.name.text, self.world.written(&field.ty));
                    let is_fitting = ask.wanted.iter().any(|wanted| fits(&field.ty, wanted));
                    let told = self.named_told(What::Field, field.name, field.name.place, signature);
                    listed.add(u8::from(!is_fitting), told);
                }
            }
            of @ (Type::BuiltIn(shape) | Type::BuiltInOf(shape, _)) => {
                let fields = table::shape(shape).map_or(&[][..], |shape| shape.fields());
                for field in fields.iter() {
                    let ty = of.field(field.name).map_or_else(|| field.types.to_owned(), |ty| self.world.written(&ty));
                    listed.add(0, item(field.name, What::Field, format!("{}: {ty}", field.name)));
                }
            }
            _ => {}
        }
    }

    fn changes_told(&self, ty: &Type, listed: &mut Listed) {
        for name in CHANGES {
            let takes = match ty {
                Type::Bool if name == "toggle" => Vec::new(),
                Type::List(of) if name != "toggle" => change_takes(name, of),
                _ => continue,
            };
            let takes: Vec<String> = takes.iter().map(|takes| self.takes_told(takes)).collect();
            listed.add(2, item(name, What::Function, format!("{name}({})", takes.join(", "))));
        }
    }

    fn functions_of(&self, ty: &Type, stands: Role, ask: &Asked, listed: &mut Listed) {
        if matches!(ty, Type::Wrong | Type::Nil) {
            return;
        }
        let is_taken = |wanted: &Type| Ties::default().fits(ty, wanted);
        let own = ask.component.iter().flat_map(|id| self.world.components[*id].functions.iter().copied());
        let seen =
            self.world.names_of(ask.file, |meaning| matches!(meaning, Meaning::Function(_) | Meaning::Extern(_)));
        let seen = seen.into_iter().filter_map(|name| self.world.meaning(ask.file, name));
        for meaning in own.map(Meaning::Function).chain(seen) {
            let (first, name) = match meaning {
                Meaning::Function(id) => {
                    let one = &self.world.functions[id];
                    (one.parameters.first(), one.tree.name.text.as_str())
                }
                Meaning::Extern(id) => {
                    let one = &self.world.externs[id];
                    (one.parameters.first(), one.name.text.as_str())
                }
                _ => continue,
            };
            if first.is_some_and(|first| is_taken(&first.ty))
                && let Some((item, _)) = self.meaning_told(name, meaning, stands)
            {
                listed.add(3, item);
            }
        }
        let takes_it = |form: &Form| {
            let first = form.arguments.first().filter(|first| !first.labelled);
            first.is_some_and(|first| first.accepts().iter().any(is_taken))
        };
        for entry in table::FUNCTIONS.iter().filter(|entry| is_right(entry.kind, stands)) {
            if !entry.name.contains('.') && entry.forms.iter().any(takes_it) {
                listed.add(4, entry_told(entry, What::Function, entry.name, takes_it));
            }
        }
    }

    fn app_name_told(&self, kind: AppName, name: &str, place: Place) -> Item {
        let what = if kind == AppName::String { What::Text } else { What::Case };
        Item { place: Some(place), ..item(name, what, format!("extern {} {name}", kind.word())) }
    }

    fn app_names_at(&self, file: u32, kind: AppName) -> Vec<(String, Place)> {
        let app = &self.world.scopes[file as usize].app;
        let names = self.world.app_names(file, kind).into_iter();
        names.filter_map(|name| Some((name.to_owned(), *app.get(&(kind, name))?))).collect()
    }

    fn choices_told(&self, ask: &Asked, ty: &Type) -> Vec<Item> {
        let mut all = Vec::new();
        let (app, shapes): (Option<AppName>, &[&str]) = match ty.unwrapped() {
            Type::Declared(id) => {
                let one = &self.world.types[id.0 as usize];
                if let TypeShape::Enum(cases) = &one.shape {
                    for (case, holds) in cases {
                        let signature = format!("{}.{}", one.name.text, self.case_told(case, holds.as_ref()));
                        let place = self.case_place(one.name.place, case);
                        all.push(Item { place, ..item(*case, What::Case, signature) });
                    }
                }
                (None, &[])
            }
            Type::Color => (Some(AppName::Color), &["color"]),
            Type::Paint => (Some(AppName::Color), &["color", "paint"]),
            Type::Curve => (None, &["curve"]),
            Type::BuiltIn(name) => (AppName::named(name), &[*name]),
            _ => (None, &[]),
        };
        if let Some(kind) = app {
            let names = self.app_names_at(ask.file, kind).into_iter();
            all.extend(names.map(|(name, place)| self.app_name_told(kind, &name, place)));
        }
        let fits = |name: &str| is_side(ask.sides, ty, name);
        for shape in shapes.iter().filter_map(|name| table::shape(name)) {
            for choice in shape.choices().iter().filter(|choice| fits(choice.name)) {
                let given: Vec<String> = choice.arguments.iter().map(argument_told).collect();
                let given = if given.is_empty() { String::new() } else { format!("({})", given.join(", ")) };
                let signature = format!("{}.{}{given}", shape.name, choice.name);
                all.push(item(choice.name, What::Case, signature));
            }
        }
        all
    }

    fn slots_told(&self, ask: &Asked, listed: &mut Listed) {
        for slot in &ask.slots {
            let gives: Vec<String> = slot.gives.iter().map(|ty| self.world.written(ty)).collect();
            let gives = if gives.is_empty() { String::new() } else { format!("({})", gives.join(", ")) };
            let place = self.slot_place(ask.filled, &slot.name);
            listed.add(0, Item { place, ..item(&slot.name, What::Slot, format!("slot {}{gives}", slot.name)) });
        }
    }

    fn views_told(&self, only: &[&str], ask: &Asked, listed: &mut Listed) {
        self.slots_told(ask, listed);
        for entry in table::VIEWS {
            let is_inner = super::view::INNER.iter().any(|(inner, _)| *inner == entry.name);
            let is_held = if only.is_empty() { !is_inner } else { only.contains(&entry.name) };
            if is_held {
                listed.add(2, entry_told(entry, What::View, entry.name, |_| true));
            }
        }
        if only.is_empty() {
            for name in self.world.names_of(ask.file, |meaning| !matches!(meaning, Meaning::Refused)) {
                match self.world.meaning(ask.file, name) {
                    Some(Meaning::Component(id)) if Some(id) != ask.component => {
                        listed.add(1, self.component_told(id));
                    }
                    Some(Meaning::File(_)) => listed.add(DECLARED, self.space_told(ask.file, name)),
                    _ => {}
                }
            }
        }
        let is_held = |name: &&&str| only.is_empty() || !matches!(**name, "slot" | "content");
        VIEW_WORDS.iter().filter(is_held).for_each(|name| listed.add(WORD, word(name)));
        let is_first = |view: Option<&View>| view.is_some_and(|view| view.place().start == ask.place.start);
        if self.world.components.iter().any(|one| is_first(one.tree.views.first())) {
            MEMBER_WORDS.iter().for_each(|name| listed.add(WORD, word(name)));
        }
    }

    fn modifiers_told(&self, roots: &[Root], ask: &Asked, listed: &mut Listed) {
        for (name, id) in &ask.heard {
            let declared = self.world.components.iter().flat_map(|one| &one.events);
            let place = declared.filter(|(_, own)| own == id).map(|(name, _)| name.place).next();
            listed.add(0, self.event_told(name, *id, place));
        }
        if roots.is_empty() {
            return;
        }
        for entry in table::MODIFIERS {
            if roots.iter().all(|root| entry.fits(root.view)) {
                let fits = |form: &Form| roots.iter().all(|root| form.fits(root.view)) || entry.forms.len() == 1;
                listed.add(1, entry_told(entry, What::Modifier, entry.name, fits));
            }
        }
        for id in 0..self.world.externs.len() {
            let one = &self.world.externs[id];
            let is_seen = self.world.meaning(ask.file, &one.name.text) == Some(Meaning::Extern(id));
            if one.kind == CodeKind::Modifier && is_seen {
                listed.add(2, self.extern_told(id).0);
            }
        }
    }

    fn types_told(&self, of: Option<u32>, ask: &Asked, listed: &mut Listed) {
        if let Some(file) = of {
            for (id, one) in self.world.types.iter().enumerate() {
                if one.name.place.file == file {
                    listed.add(0, self.type_told(id));
                }
            }
            return;
        }
        let inside = |place: Place| place.file == 0 && (place.start..place.end).contains(&ask.place.start);
        for one in self.world.functions.iter().filter(|one| inside(one.tree.place)) {
            for generic in &one.tree.generics {
                listed.add(0, Item { place: Some(generic.place), ..item(&generic.text, What::Type, "") });
            }
        }
        for name in self.world.names_of(0, |meaning| matches!(meaning, Meaning::Type(_) | Meaning::File(_))) {
            match self.world.meaning(0, name) {
                Some(Meaning::Type(id)) => listed.add(1, self.type_told(id)),
                _ => listed.add(DECLARED, self.space_told(0, name)),
            }
        }
        for (name, _) in PLAIN {
            let says = table::shape(name).map_or("", |shape| shape.says);
            listed.add(0, Item { says: says.to_owned(), ..item(name, What::Type, "") });
        }
        for shape in table::SHAPES.iter().filter(|shape| shape.of.is_none()) {
            listed.add(2, Item { says: shape.says.to_owned(), ..item(shape.name, What::Type, fields_of(shape)) });
        }
    }

    fn declared_told(&self, place: Place, listed: &mut Listed) {
        let world = self.world;
        if let Some(local) = self.locals.iter().find(|local| local.place == place) {
            return listed.add(0, self.local_told(local));
        }
        let types = world.types.iter().position(|one| one.name.place == place).map(|id| self.type_told(id));
        let constant = || {
            let id = world.constants.iter().position(|one| one.name.place == place)?;
            self.meaning_told(&world.constants[id].name.text, Meaning::Constant(id), Role::Value).map(|(item, _)| item)
        };
        let function = || {
            let id = world.functions.iter().position(|one| one.tree.name.place == place)?;
            Some(self.function_told(id).0)
        };
        let environment = || {
            let id = world.environments.iter().position(|one| one.tree.name.place == place)?;
            Some(self.environment_item(id))
        };
        let component = || {
            let id = world.components.iter().position(|one| one.tree.name.place == place)?;
            Some(self.component_told(id))
        };
        let named = || {
            let scope = world.scopes.get(place.file as usize)?;
            if let Some((name, _)) = scope.seen.iter().find(|(_, declared)| {
                declared.place == place && matches!(declared.meaning, Meaning::File(_) | Meaning::Library(_))
            }) {
                return Some(self.space_told(place.file, name));
            }
            let ((kind, name), _) = scope.app.iter().find(|(_, at)| **at == place)?;
            Some(self.app_name_told(*kind, name, place))
        };
        let code = || Some(self.extern_told(world.externs.iter().position(|one| one.name.place == place)?).0);
        let event = || {
            let (name, id) = world.components.iter().flat_map(|one| &one.events).find(|one| one.0.place == place)?;
            Some(self.event_told(&name.text, *id, Some(name.place)))
        };
        let part = || self.part_told(place);
        let found = types.or_else(constant).or_else(function).or_else(component).or_else(code).or_else(event);
        let found = found.or_else(environment).or_else(named).or_else(part);
        found.into_iter().for_each(|one| listed.add(0, one));
    }

    fn case_place(&self, of: Place, name: &str) -> Option<Place> {
        let declarations = &self.files.get(of.file)?.tree.declarations;
        let cases = declarations.iter().find_map(|one| match one {
            Declaration::Enum(one) if one.name.place == of => Some(&one.cases),
            _ => None,
        });
        cases?.iter().find(|case| case.name.text == name).map(|case| case.name.place)
    }

    fn slot_place(&self, component: Option<usize>, name: &str) -> Option<Place> {
        let mut found = None;
        for_every_view(&self.world.components[component?].tree.views, |view| {
            if let View::Slot(slot) = view
                && slot.name.text == name
            {
                found = Some(slot.name.place);
            }
        });
        found
    }

    fn part_told(&self, asked: Place) -> Option<Item> {
        let mut externs = self.world.externs.iter().flat_map(|one| &one.parameters);
        if let Some(one) = externs.find(|one| one.name.place == asked) {
            let signature = format!("{}: {}", one.name.text, self.world.written(&one.ty));
            return Some(Item { place: Some(asked), ..item(&one.name.text, What::Value, signature) });
        }
        let mut parts: Vec<(What, &Name, Place)> = Vec::new();
        for declaration in &self.files.get(asked.file)?.tree.declarations {
            match declaration {
                Declaration::Record(one) => {
                    parts.extend(one.fields.iter().map(|field| (What::Field, &field.name, field.place)));
                }
                Declaration::Enum(one) => {
                    parts.extend(one.cases.iter().map(|case| (What::Case, &case.name, case.place)));
                }
                _ => {}
            }
        }
        for component in &self.world.components {
            for member in &component.tree.members {
                if let Member::Event(event) = member {
                    parts.extend(event.parameters.iter().map(|one| (What::Value, &one.name, one.place)));
                }
            }
            for_every_view(&component.tree.views, |view| {
                if let View::Slot(slot) = view {
                    parts.push((What::Slot, &slot.name, slot.name.place));
                }
            });
        }
        let (what, name, whole) = parts.into_iter().find(|(_, name, _)| name.place == asked)?;
        let written = self.files.written(whole);
        let signature = if what == What::Slot { format!("slot {written}") } else { written.to_owned() };
        Some(self.named_told(what, name, whole, signature))
    }

    fn word_told(&self, place: Place, listed: &mut Listed) {
        let Some(file) = self.files.get(place.file) else { return };
        let mut before = None;
        for token in Lexer::new(&file.text, place.file).tokens() {
            let TokenKind::Word(name) = token.kind else { continue };
            if token.place == place {
                let whole = before.map_or_else(|| name.clone(), |before: String| format!("{before} {name}"));
                if let Some(known) = table::word(&whole).or_else(|| table::word(&name)) {
                    listed.add(WORD, Item { says: known.says.to_owned(), ..item(name, What::Word, "") });
                }
                return;
            }
            before = Some(name).filter(|name| name == "extern");
        }
    }

    fn ids(&self) -> Vec<(String, Place)> {
        let mut all: Vec<(String, Place)> = Vec::new();
        for component in &self.world.components {
            for_every_view(&component.tree.views, |view| {
                let View::Call(call) = view else { return };
                for modifier in call.modifiers.iter().filter(|modifier| modifier.name.text == "id") {
                    if let Some(tree::Argument { value: ArgumentValue::Value(e), .. }) = modifier.arguments.first()
                        && let ExprKind::Text(pieces) = &e.kind
                        && let [Piece::Text(id)] = pieces.as_slice()
                    {
                        all.push((id.clone(), e.place));
                    }
                }
            });
        }
        all.sort_by_key(|(_, place)| (place.file, place.start));
        all
    }
}

fn fits(ty: &Type, wanted: &Type) -> bool {
    let is_known = |ty: &Type| !matches!(ty, Type::Wrong | Type::Generic(_) | Type::Nil);
    is_known(ty) && is_known(wanted) && (ty.fits(wanted) || ty.widened(wanted).is_some())
}
