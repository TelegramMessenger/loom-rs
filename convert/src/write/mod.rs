mod around;
mod calls;
mod comments;
mod decided;
mod exprs;
mod growing;
pub mod homes;
mod justified;
pub mod keyed;
mod lists;
mod make;
mod modifiers;
mod motion;
pub mod names;
mod page;
mod props;
mod shown;
mod statements;
mod twice;
pub mod types;
mod usual;
mod views;

use std::collections::{BTreeMap, BTreeSet, HashSet};

use loom_compiler::next::parser::parse;
use loom_compiler::next::place::Place;
use loom_compiler::next::print::print;
use loom_compiler::next::syntax::{
    AppName, Argument, ArgumentValue, CodeKind, Declaration, Expr, Extern, ExternItem, File, Import, Modifier, Name,
    Parameter, Step, Target, TypeName,
};
use loom_compiler::next::{CONVERTED, table};

use crate::know::ty::Ty;
use crate::know::{Know, Owner, SlotKind};
use crate::old::tree::{self, ExprKind as Old, Item, Word};
use crate::project::{Project, Source};
use crate::report::{Level, Note};
use crate::verify::{Page, is_checked, verify};
use homes::Homes;
use names::{Externs, is_name, joined_name};
use types::{Records, capital};
pub use views::SCROLLS;

pub struct Converted {
    pub pages: Vec<(String, String)>,
    pub notes: Vec<Note>,
    pub components: BTreeMap<String, String>,
    pub is_checked: bool,
}

#[derive(Clone)]
struct Code {
    kind: CodeKind,
    parameters: Vec<(String, Ty)>,
    needed: usize,
    result: Ty,
    is_told: bool,
}

type Codes = BTreeMap<(Option<String>, String), Code>;

#[derive(Default)]
pub struct Draft {
    imports: Vec<Import>,
    declarations: Vec<Declaration>,
    externs: Externs,
    code: Vec<ExternItem>,
    libraries: BTreeMap<String, Vec<ExternItem>>,
}

struct Whole<'a> {
    decided: decided::Decided<'a>,
    uses: shown::Uses<'a>,
    homes: Homes,
    records: Records,
    lifted: BTreeSet<usize>,
    outside: BTreeSet<Owner>,
    alone: HashSet<*const tree::ViewCall>,
    around: around::Around,
}

pub struct Writer<'a> {
    know: &'a Know<'a>,
    project: &'a Project,
    file: usize,
    whole: &'a Whole<'a>,
    held: Vec<(String, String)>,
    externs: Externs,
    strings: BTreeSet<String>,
    code: Codes,
    called_as: CodeKind,
    event_name: String,
    event_uses: bool,
    event: String,
    is_latest: bool,
    is_keyed: bool,
    owner: Owner,
    returns: Ty,
    move_key: Option<Expr>,
    moved: Option<Expr>,
    move_uses: bool,
    waiting_load: Vec<(*const tree::ViewCall, Modifier)>,
    scroll_end: Option<views::ScrollEnd>,
    scroll_load: Option<Modifier>,
    loads_again: Vec<(Place, &'a tree::Expr)>,
    never: Vec<usize>,
    holder: names::Holder<'a>,
    on_use: bool,
    view: String,
    around: u8,
    may_be_decided: bool,
    usual: Option<usual::Usual>,
    control: Option<String>,
    here: Place,
    unsaid: BTreeMap<String, Place>,
    notes: Vec<Note>,
}

const NEW_NAME: &str = "an event with a new name";

pub fn message_name(name: &str) -> String {
    if is_name(name) { name.into() } else { joined_name(name) }
}

const PICKED: &str = "Picked";

pub fn is_a_views(event: &str) -> bool {
    table::modifier(&format!("on{}", capital(event))).is_some()
}

pub fn picked(name: &str) -> impl Iterator<Item = String> {
    let first = format!("{name}{PICKED}");
    std::iter::once(first.clone()).chain((2..).map(move |i| format!("{first}{i}")))
}

pub fn name_before(event: &str) -> Option<&str> {
    let base = event.trim_end_matches(|c: char| c.is_ascii_digit()).strip_suffix(PICKED)?;
    is_a_views(base).then_some(base)
}

pub fn convert(project: &Project, externs_in: Option<&str>) -> Converted {
    let know = Know::new(project);
    let whole = Whole::new(&know, project);
    let mut notes = Vec::new();
    let mut drafts: BTreeMap<usize, Draft> = BTreeMap::new();
    let shared = project.sources.iter().position(|source| source.is_shared && source.converted.is_none());
    let has_one_place = shared.is_some() || externs_in.is_some();
    let mut all_code = Codes::new();
    let mut all_names = Externs::default();
    for file in order(project) {
        let source = &project.sources[file];
        if source.converted.is_some() {
            continue;
        }
        let mut writer = Writer::new(&know, project, &whole, file);
        if let Some((line, mistake)) = &source.mistake {
            let what = format!("the old compiler can't read this page either: {mistake}");
            writer.note(*line, Level::Ask, "a page that can't be read", &what);
            notes.append(&mut writer.notes);
            continue;
        }
        let mut draft = writer.page();
        for key in std::mem::take(&mut writer.strings) {
            if is_name(&key) {
                writer.externs.add(AppName::String, &key);
            }
        }
        let mut code = std::mem::take(&mut writer.code);
        code.retain(|(library, name), _| !is_declared(project, library.as_deref(), name));
        let externs = std::mem::take(&mut writer.externs);
        if has_one_place {
            for (name, one) in code {
                join(&mut all_code, name, one);
            }
            all_names.take(&externs);
        } else {
            writer.put_code(code, &mut draft);
            draft.externs = externs;
        }
        notes.append(&mut writer.notes);
        drafts.insert(file, draft);
    }
    notes.extend(justified::justify(project, &mut drafts));
    let mut pages = Vec::new();
    if has_one_place {
        let at = shared.unwrap_or(0);
        let mut writer = Writer::new(&know, project, &whole, at);
        let mut draft = shared.and_then(|at| drafts.remove(&at)).unwrap_or_default();
        writer.put_code(all_code, &mut draft);
        draft.externs = all_names;
        notes.append(&mut writer.notes);
        if let Some(at) = shared {
            drafts.insert(at, draft);
        } else if let Some(name) = externs_in {
            pages.push((name.to_owned(), marked(&print(&finished(draft)))));
        }
    }
    let written = project.sources.iter().enumerate();
    let written =
        written.filter_map(|(at, source)| Some((at, Externs::read(&source.converted.as_ref()?.declarations))));
    let mut known: BTreeMap<usize, Externs> = written.collect();
    let common = project.sources.iter().position(|source| source.is_shared && source.converted.is_some());
    let mut components: BTreeMap<String, String> = BTreeMap::new();
    for file in order(project) {
        let Some(mut draft) = drafts.remove(&file) else { continue };
        for (alias, at) in &project.sources[file].imports {
            if alias.is_none()
                && let Some(other) = known.get(at)
            {
                draft.externs = draft.externs.without(other);
            }
        }
        if let Some(other) = common.and_then(|at| known.get(&at)) {
            draft.externs = draft.externs.without(other);
        }
        let mut own = Externs::default();
        own.take(&draft.externs);
        known.insert(file, own);
        let last = draft.declarations.iter().rev().find_map(|declaration| match declaration {
            Declaration::Component(component) => Some(component.name.text.clone()),
            _ => None,
        });
        components.extend(last.map(|name| (project.sources[file].name.clone(), name)));
        let source = &project.sources[file];
        let placed = comments::placed(finished(draft), &source.text, &source.tree.comments, file as u32);
        let text = marked(&placed.text);
        for comment in &placed.homeless {
            let line = project.line(file, comment.place.start);
            let what = "the code of this comment is gone, so it stands at the top now: keep it or delete it".into();
            let reason = "a comment whose code is gone";
            notes.push(Note { file: source.name.clone(), line, level: Level::Check, reason, what });
        }
        let (again, mistakes) = parse(&text, 0);
        let mut problem = |line: u32, what: String| {
            let reason = "a fault of the converter";
            notes.push(Note { file: source.name.clone(), line, level: Level::Ask, reason, what });
        };
        for mistake in mistakes.iter().take(1) {
            let at = 1 + text[..(mistake.place.start as usize).min(text.len())].matches('\n').count();
            problem(1, format!("line {at} of the new page can't be read: {}", mistake.message));
        }
        let lost = (source.tree.comments.len() + 1).saturating_sub(again.comments.len());
        if !placed.is_same {
            problem(1, "this page's comments may stand at other code: look at each".into());
        }
        if mistakes.is_empty() && lost > 0 {
            problem(1, format!("{lost} comments are missing in the new page"));
        }
        pages.push((source.name.clone(), text));
    }
    pages.sort();
    let old = project.sources.iter().filter(|source| source.converted.is_some());
    let old = old.map(|source| Page { name: &source.name, text: &source.text, component: last_component(source) });
    let new = pages.iter().map(|(name, text)| Page { name, text, component: components.get(name).map(String::as_str) });
    let common = project.sources.iter().find(|source| source.is_shared).map(|source| source.name.as_str());
    let refused = verify(&new.chain(old).collect::<Vec<_>>(), common.or(externs_in), &notes);
    notes.extend(refused);
    notes.sort();
    notes.dedup();
    Converted { pages, notes, components, is_checked: is_checked() }
}

fn last_component(source: &Source) -> Option<&str> {
    source.converted.as_ref()?.declarations.iter().rev().find_map(|declaration| match declaration {
        Declaration::Component(component) => Some(&*component.name.text),
        _ => None,
    })
}

fn is_declared(project: &Project, library: Option<&str>, name: &str) -> bool {
    let shared = project.sources.iter().filter(|source| source.is_shared);
    let is_it = |item: &ExternItem| matches!(item, ExternItem::Code { name: known, .. } if known.text == name);
    shared.filter_map(|source| source.converted.as_ref()).flat_map(|tree| &tree.declarations).any(|declaration| {
        match declaration {
            Declaration::Extern(Extern::Item(item)) => library.is_none() && is_it(item),
            Declaration::Extern(Extern::Library { name, items, .. }) => {
                library == Some(&*name.text) && items.iter().any(is_it)
            }
            _ => false,
        }
    })
}

fn marked(text: &str) -> String {
    format!("{CONVERTED}\n{text}")
}

fn finished(draft: Draft) -> File {
    let mut declarations = Vec::new();
    let mut code = draft.code;
    code.sort_by_key(|item| matches!(item, ExternItem::Code { kind, .. } if *kind == CodeKind::Modifier));
    declarations.extend(draft.externs.declarations());
    declarations.extend(code.into_iter().map(|item| Declaration::Extern(Extern::Item(item))));
    declarations.extend(draft.libraries.into_iter().map(|(name, items)| {
        Declaration::Extern(Extern::Library { name: make::name(&name), items, place: Place::default() })
    }));
    declarations.extend(draft.declarations);
    File { imports: draft.imports, declarations, comments: Vec::new() }
}

fn order(project: &Project) -> Vec<usize> {
    fn visit(project: &Project, file: usize, seen: &mut BTreeSet<usize>, out: &mut Vec<usize>) {
        if !seen.insert(file) {
            return;
        }
        for (_, at) in &project.sources[file].imports {
            visit(project, *at, seen, out);
        }
        out.push(file);
    }
    let (mut seen, mut out) = (BTreeSet::new(), Vec::new());
    let shared = (0..project.sources.len()).filter(|at| project.sources[*at].is_shared);
    for file in shared.chain(0..project.sources.len()) {
        visit(project, file, &mut seen, &mut out);
    }
    out
}

fn join(all: &mut Codes, name: (Option<String>, String), code: Code) {
    match all.get_mut(&name) {
        None => {
            all.insert(name, code);
        }
        Some(known) => {
            known.needed = known.needed.min(code.needed);
            for (i, (label, ty)) in code.parameters.into_iter().enumerate() {
                match known.parameters.get_mut(i) {
                    Some((_, all)) => *all = all.joined(&ty),
                    None => known.parameters.push((label, ty)),
                }
            }
            known.result = known.result.joined(&code.result);
            known.is_told |= code.is_told;
            if known.kind == CodeKind::Action {
                known.kind = code.kind;
            }
        }
    }
}

impl<'a> Whole<'a> {
    fn new(know: &Know, project: &'a Project) -> Whole<'a> {
        let mut lifted = BTreeSet::new();
        let states = |file: usize| {
            project.sources[file].tree.items.iter().filter_map(move |item| match item {
                Item::State(state) => Some((file, state)),
                _ => None,
            })
        };
        let mut fixed = Vec::new();
        for (file, state) in (0..project.sources.len()).flat_map(states) {
            let Some(at) = know.slot_at(&state.name) else { continue };
            if state.word == Word::Let && state.source.is_none() {
                fixed.push((at, know.reached(&Owner::State(file, state.name.text.clone())).reads));
            } else {
                lifted.insert(at);
            }
        }
        loop {
            let before = lifted.len();
            for (at, reads) in &fixed {
                if reads.iter().any(|read| read != at && lifted.contains(read)) {
                    lifted.insert(*at);
                }
            }
            if lifted.len() == before {
                break;
            }
        }
        let mut outside = BTreeSet::new();
        for owner in know.reaches.keys().filter(|owner| matches!(owner, Owner::Component(..))) {
            let calls = know.reached(owner).calls;
            let is_outside = |owner: &Owner| matches!(owner, Owner::Function(..)) && !know.is_action(owner);
            outside.extend(calls.into_iter().filter(is_outside));
        }
        let homes = Homes::new(know);
        let records = Records::new(know, &homes, &order(project));
        let decided = decided::Decided::new(project, know);
        Whole {
            decided,
            uses: shown::Uses::new(project),
            homes,
            records,
            lifted,
            outside,
            alone: lists::alone(project),
            around: around::around(project),
        }
    }
}

impl<'a> Writer<'a> {
    fn new(know: &'a Know<'a>, project: &'a Project, whole: &'a Whole<'a>, file: usize) -> Writer<'a> {
        Writer {
            know,
            project,
            file,
            whole,
            held: Vec::new(),
            externs: Externs::default(),
            strings: BTreeSet::new(),
            code: Codes::new(),
            called_as: CodeKind::Function,
            event_name: String::new(),
            event_uses: false,
            event: String::new(),
            is_latest: false,
            is_keyed: false,
            owner: Owner::Page(file),
            returns: Ty::Unknown,
            move_key: None,
            moved: None,
            move_uses: false,
            waiting_load: Vec::new(),
            scroll_end: None,
            scroll_load: None,
            loads_again: Vec::new(),
            never: Vec::new(),
            holder: names::Holder::Other,
            on_use: false,
            view: String::new(),
            around: 0,
            may_be_decided: false,
            usual: None,
            control: None,
            here: Place::default(),
            unsaid: BTreeMap::new(),
            notes: Vec::new(),
        }
    }

    pub fn is_lifted(&self, name: &tree::State) -> bool {
        self.know.slot_at(&name.name).is_some_and(|at| self.whole.lifted.contains(&at))
    }

    fn note(&mut self, line: u32, level: Level, reason: &'static str, what: &str) {
        let file = self.project.sources[self.file].name.clone();
        let note = Note { file, line, level, reason, what: what.into() };
        if !self.notes.contains(&note) {
            self.notes.push(note);
        }
    }

    pub fn tell(&mut self, place: Place, level: Level, reason: &'static str, what: &str) {
        let place = if place.is_nowhere() { self.here } else { place };
        let line = self.project.line(self.file, place.start);
        self.note(line, level, reason, what);
    }

    pub fn ask(&mut self, place: Place, reason: &'static str, what: &str) {
        self.tell(place, Level::Ask, reason, what);
    }

    pub fn look(&mut self, place: Place, reason: &'static str, what: &str) {
        self.tell(place, Level::Check, reason, what);
    }

    pub fn renamed(&self, name: &str) -> String {
        if is_name(name) { name.into() } else { format!("{name}Value") }
    }

    pub fn handler(&self, name: &str) -> Option<&'a tree::Handler> {
        self.project.sources[self.file].tree.items.iter().find_map(|item| match item {
            Item::Handler(handler) if handler.name.text == name => Some(handler),
            _ => None,
        })
    }

    pub fn handler_name(&self, name: &str) -> String {
        let is_taken = self.project.state(self.file, name).is_some()
            || self.project.function(self.file, name).is_some()
            || table::function(name).is_some()
            || !is_name(name);
        if is_taken { format!("handle{}", capital(name)) } else { name.into() }
    }

    pub fn function_name(&self, name: &str) -> String {
        if table::function(name).is_some() || table::modifier(name).is_some() {
            return format!("own{}", capital(name));
        }
        self.renamed(name)
    }

    pub fn event_name(&mut self, name: &str, place: Place) -> String {
        let is_component = matches!(self.owner, Owner::Component(..));
        let new = match name {
            _ if is_component => self.know.sent_name(name),
            "link" if !self.gives_a_link() => self.know.picked_name(name),
            _ => message_name(name),
        };
        if new != name && !is_component {
            self.ask_renamed(name, &new, place);
        }
        new
    }

    fn ask_renamed(&mut self, name: &str, new: &str, place: Place) {
        let what = format!("the app hears \"{name}\" as `{new}` now: have it listen for that");
        if !self.notes.iter().any(|note| note.what == what) {
            self.ask(place, NEW_NAME, &what);
        }
    }

    fn is_heard_in_a_page(&self, name: &str) -> bool {
        matches!(self.owner, Owner::Component(..)) && self.has_a_handler(name)
    }

    fn has_a_handler(&self, name: &str) -> bool {
        let mut items = self.project.sources.iter().flat_map(|source| &source.tree.items);
        items.any(|item| matches!(item, Item::Handler(handler) if handler.name.text == name))
    }

    fn ask_what_is_not_heard_here(&mut self, component: &Owner, name: &str, place: Place) {
        if !self.has_a_handler(name) && !self.know.is_converted_event(component, &self.know.sent_name(name)) {
            return;
        }
        let sent = self.know.events.iter().filter(|((_, sent), _)| sent == name);
        let types: Vec<Ty> = sent.flat_map(|(_, given)| given.iter().map(|(_, ty)| ty.clone())).collect();
        for ty in types {
            self.ask_what_the_app_hears(name, place, &ty);
        }
    }

    fn gives_a_link(&self) -> bool {
        matches!(&self.event_parameters("link")[..], [(_, ty)] if ty.plain() == &Ty::Text)
    }

    pub fn slot_type(&self, name: &Name) -> Ty {
        self.know.slot(name).map(|slot| slot.ty.clone()).unwrap_or_default()
    }

    pub fn given_states(&self, owner: &Owner) -> Vec<(usize, bool)> {
        let is_given = match owner {
            Owner::Component(..) => true,
            Owner::Function(..) => self.whole.outside.contains(owner),
            _ => false,
        };
        if !is_given {
            return Vec::new();
        }
        let reach = self.know.reached(owner);
        let lifted = reach.reads.iter().filter(|at| self.whole.lifted.contains(at));
        lifted.map(|at| (*at, reach.changes.contains(at))).collect()
    }

    pub fn states_for(&mut self, owner: &Owner) -> Vec<Argument> {
        let states = self.given_states(owner);
        for (at, _) in &states {
            let name = self.know.slots[*at].name.clone();
            if !self.has_state(&name) {
                let what = format!("what is shown here needs the page's `{name}`, and this page has none");
                self.ask(self.here, "a state that this page lacks", &what);
            }
        }
        let arguments = states.into_iter().map(|(at, is_changed)| {
            let name = self.renamed(&self.know.slots[at].name);
            let value = if is_changed { bound(&name) } else { ArgumentValue::Value(make::named(&name)) };
            Argument { label: Some(make::name(&name)), value }
        });
        arguments.collect()
    }

    pub fn needed_states(&self, parameters: &[Parameter], given: &[Option<&tree::Argument>]) -> Vec<Argument> {
        let missing =
            parameters.iter().zip(given).filter(|(parameter, given)| given.is_none() && parameter.default.is_none());
        let known = missing.filter(|(parameter, _)| self.has_state(&parameter.name.text));
        let arguments = known.map(|(parameter, _)| {
            let name = parameter.name.text.as_str();
            let value = if parameter.binding { bound(name) } else { ArgumentValue::Value(make::named(name)) };
            Argument { label: Some(make::name(name)), value }
        });
        arguments.collect()
    }

    fn has_state(&self, name: &str) -> bool {
        match &self.owner {
            Owner::Component(..) => {
                self.given_states(&self.owner).iter().any(|(at, _)| self.know.slots[*at].name == name)
            }
            _ => self.project.state(self.file, name).is_some(),
        }
    }

    pub fn state_parameters(&mut self, owner: &Owner, taken: &[tree::Parameter], place: Place) -> Vec<Parameter> {
        let mut out = Vec::new();
        for (at, binding) in self.given_states(owner) {
            let slot = &self.know.slots[at];
            let name = self.renamed(&slot.name);
            if taken.iter().any(|parameter| parameter.name.text == slot.name) {
                let what = format!("`{name}` is a parameter here and a state of the page too: rename one");
                self.ask(place, "a state under a parameter's name", &what);
                continue;
            }
            let ty = self.told_type(&slot.ty.clone(), place, &name);
            if let Owner::Component(_, component) = owner {
                let sign = if binding { "$" } else { "" };
                let (reason, what) = if self.know.uses_itself(owner, at) {
                    let what = format!("{component} gets the page's state `{name}` as {sign}{name}");
                    ("a component that reads the page's states", what)
                } else {
                    let what =
                        format!("{component} gets the page's state `{name}` as {sign}{name}, only to hand it on");
                    ("a component that hands a state on", what)
                };
                self.tell(place, Level::Info, reason, &what);
            }
            out.push(Parameter { binding, name: make::name(&name), ty, default: None, place: Place::default() });
        }
        out
    }

    pub fn told_type(&mut self, ty: &Ty, place: Place, name: &str) -> TypeName {
        if !self.is_told(ty) && !self.has_asked(place) {
            let what = format!("nothing says what `{name}` holds: write its type");
            self.ask(place, "a type that nothing says", &what);
        }
        self.type_name(ty)
    }

    fn has_asked(&self, place: Place) -> bool {
        let line = self.project.line(self.file, place.start);
        self.notes.iter().any(|note| note.line == line && note.what.ends_with(" gives: write it at its extern"))
    }

    pub fn needed_type(
        &mut self,
        ty: &Ty,
        value: &tree::Expr,
        was: Option<&tree::TypeName>,
        name: &str,
    ) -> Option<TypeName> {
        if let Some(was) = was {
            return Some(self.placed_type(ty, was.place));
        }
        if self.is_clear(ty, value) {
            return None;
        }
        if !self.is_told(ty) && !matches!(value.kind, Old::Nil | Old::List(_) | Old::Record(_)) {
            return None;
        }
        Some(self.told_type(ty, value.place, name))
    }

    fn is_clear(&self, ty: &Ty, value: &tree::Expr) -> bool {
        match (&value.kind, ty) {
            (Old::Nil, _) => false,
            (Old::Case(..), _) => false,
            (Old::Field { of, .. }, _) if matches!(self.know.used(of), Some(crate::know::Use::Type(_))) => false,
            (Old::Choose(_, a, b), _) => self.is_clear(ty, a) && self.is_clear(ty, b),
            (Old::List(items), Ty::List(of)) => items.first().is_some_and(|first| self.is_clear(of, first)),
            (Old::Record(entries), Ty::Map(of)) => entries.iter().any(|entry| match entry {
                tree::Entry::Field { value, .. } => self.is_clear(of, value),
                tree::Entry::Spread(_) => true,
            }),
            (Old::Record(entries), _) => !entries.is_empty() && !ty.is_optional(),
            (Old::Text(_), _) => matches!(ty, Ty::Text | Ty::Written),
            (Old::Number(..), Ty::Number) => self.ty(value) != Ty::Int,
            (_, Ty::Optional(_)) => self.ty(value).is_optional(),
            (_, Ty::Number) => self.ty(value) != Ty::Int,
            _ => true,
        }
    }

    pub fn app_function(
        &mut self,
        library: Option<&str>,
        name: &str,
        kind: CodeKind,
        parameters: Vec<(String, Ty)>,
        result: Ty,
        place: Place,
    ) {
        let has_result = kind.has_result();
        if has_result && !self.is_told(&result) {
            let what = format!("nothing says what {name} gives: write it at its extern");
            self.ask(place, "a type that nothing says", &what);
        }
        let result = if has_result { result } else { Ty::Unknown };
        let needed = parameters.len();
        let code = Code { kind, parameters, needed, result, is_told: has_result };
        join(&mut self.code, (library.map(str::to_owned), name.to_owned()), code);
    }

    fn put_code(&mut self, code: Codes, draft: &mut Draft) {
        for ((library, name), code) in code {
            let mut used = BTreeSet::new();
            let mut parameters = Vec::new();
            for (i, (label, ty)) in code.parameters.into_iter().enumerate() {
                let label = free_name(&label, &mut used);
                let ty = crate::know::finished(&ty);
                let is_needed = i < code.needed;
                let ty = if is_needed { ty } else { Ty::optional(ty) };
                let default = (!is_needed).then(|| make::made(loom_compiler::next::syntax::ExprKind::Nil));
                if !self.is_told(&ty) {
                    let what = format!("nothing says what {name} takes as `{label}`: write its type");
                    self.note(1, Level::Ask, "a type that nothing says", &what);
                }
                let ty = self.type_name(&ty);
                let name = make::name(&label);
                parameters.push(Parameter { binding: false, name, ty, default, place: Place::default() });
            }
            let result = code.is_told.then(|| self.type_name(&crate::know::finished(&code.result)));
            let name = make::name(&name);
            let item = ExternItem::Code { kind: code.kind, name, parameters, result, place: Place::default() };
            match library {
                Some(library) => draft.libraries.entry(library).or_default().push(item),
                None => draft.code.push(item),
            }
        }
    }

    pub fn heard(&mut self, component: &Owner, place: Place) -> Vec<Modifier> {
        if !matches!(self.owner, Owner::Page(_)) {
            return Vec::new();
        }
        let mut out = Vec::new();
        for (name, function) in self.know.messages(component) {
            let heard = self.know.names_heard(component, &name);
            let (names, of, is_exclusive) = match &function {
                Some(Owner::Function(file, called)) => {
                    let Some((_, function)) = self.project.function(*file, called) else { continue };
                    (
                        function.parameters.iter().map(|p| p.name.text.clone()).collect(),
                        self.function_name(called),
                        false,
                    )
                }
                None if heard.is_empty() => continue,
                _ => match (self.handler(&name), self.project.converted_function(self.file, &name)) {
                    (Some(handler), _) => {
                        if let Some(was) = name_before(&name).filter(|_| self.know.is_converted_event(component, &name))
                        {
                            let what = format!(
                                "if `{name}` was \"{was}\" before its file was converted, the app heard it, and \
                                 this page's own `{name}` runs now: rename one"
                            );
                            self.ask(place, NEW_NAME, &what);
                        }
                        let names: Vec<String> = handler.names.iter().map(|name| name.text.clone()).collect();
                        (names, self.handler_name(&name), handler.is_exclusive)
                    }
                    (None, Some((_, function))) => {
                        let names = function.parameters.iter().map(|parameter| parameter.name.text.clone());
                        (names.collect(), function.name.text.clone(), false)
                    }
                    (None, None) => {
                        let was = name_before(&name).unwrap_or(&name);
                        let is_heard_here = self.handler(was).is_some();
                        let names = heard.iter().filter(|new| *new != was && !is_heard_here);
                        let unheard: Vec<&String> = names.filter(|new| self.handler(new).is_none()).collect();
                        for new in unheard {
                            self.ask_renamed(was, new, place);
                        }
                        self.ask_what_is_not_heard_here(component, was, place);
                        continue;
                    }
                },
            };
            let arguments = names.iter().map(|name| make::plain(make::named(&self.renamed(name)))).collect();
            let call = loom_compiler::next::syntax::Statement::Do(make::call(make::named(&of), arguments));
            let names = names.iter().map(|name| make::name(&self.renamed(name))).collect();
            let body = loom_compiler::next::syntax::BlockBody::Actions(vec![call]);
            let block = loom_compiler::next::syntax::Block { names, body, place: Place::default() };
            for new in heard {
                let exclusive = is_exclusive.then(|| make::labelled("exclusive", make::yes(true)));
                out.push(Modifier {
                    name: make::name(&format!("on{}", capital(&new))),
                    arguments: exclusive.into_iter().collect(),
                    block: Some(block.clone()),
                    place: Place::default(),
                });
            }
        }
        out
    }

    pub fn is_own(&self, at: usize) -> bool {
        let slot = &self.know.slots[at];
        slot.file == self.file && matches!(slot.kind, SlotKind::State(_))
    }
}

fn bound(name: &str) -> ArgumentValue {
    ArgumentValue::Binding(Target { name: make::name(name), steps: Vec::<Step>::new(), place: Place::default() })
}

pub fn free_name(name: &str, used: &mut BTreeSet<String>) -> String {
    let base = if is_name(name) { name.to_owned() } else { "value".to_owned() };
    let name = if used.contains(&base) {
        (2..).map(|i| format!("{base}{i}")).find(|name| !used.contains(name)).expect("one is free")
    } else {
        base
    };
    used.insert(name.clone());
    name
}
