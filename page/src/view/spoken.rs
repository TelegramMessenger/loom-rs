use std::mem;
use std::rc::Rc;

use super::View;
use super::focus::{WHOLE, links, off_page, tap_around};
use super::radios::{self, Radio};
use super::reorder::{AHEAD, BACK, Search, Ways, Words};
use super::sections::Places;
use crate::document::{Document, NodeKind, PropKey, PropValue};
use crate::drawing::{
    CHANGE_ADDED, CHANGE_CHILDREN, CHANGE_CONTENT, Content, Control, ControlKind, Drawing, Entry, IS_DISABLED, Look,
    SCROLL_PAGES, TAKES_FOCUS, Text, empty,
};
use crate::items::{Items, NO_ITEM};
use crate::layout::Layout;
use crate::value::Value;

pub const PRESS: u32 = 1;
pub const MENU: u32 = 2;
pub const TOGGLE: u32 = 4;
pub const ON: u32 = 8;
pub const SELECTABLE: u32 = 16;
pub const SELECTED: u32 = 32;
pub const FOCUSABLE: u32 = 64;
pub const DISABLED: u32 = 128;
pub const HAS_VALUE: u32 = 256;
pub const MIXED: u32 = 512;

pub const ADDED: u32 = 1;
pub const NAME: u32 = 2;
pub const VALUE: u32 = 4;
pub const STATE: u32 = 8;
pub const CHILDREN: u32 = 16;

const NO_INDEX: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum Role {
    #[default]
    Group,
    Text,
    Heading,
    Image,
    Link,
    Button,
    CheckBox,
    RadioButton,
    Switch,
    Slider,
    Progress,
    Tab,
    List,
    Row,
    Field,
    Content,
    ComboBox,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spoken {
    pub item: u32,
    pub id: u64,
    pub part: u32,
    pub parent: u32,
    pub end: u32,
    pub role: Role,
    pub flags: u32,
    pub label: Rc<str>,
    pub value_text: Rc<str>,
    pub help: Rc<str>,
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub place: u64,
    pub places: u64,
    pub actions: Vec<Rc<str>>,
    kids: u64,
}

impl Role {
    pub(super) fn of(name: &str) -> Option<Role> {
        named(name)?.role()
    }

    pub(super) fn is_state(self) -> bool {
        matches!(self, Role::CheckBox | Role::RadioButton | Role::Switch)
    }
}

impl Spoken {
    fn new(entry: &Entry, part: u32, parent: u32, role: Role) -> Spoken {
        Spoken {
            item: entry.item,
            id: entry.id,
            part,
            parent,
            end: 0,
            role,
            flags: 0,
            label: empty(),
            value_text: empty(),
            help: empty(),
            value: 0.0,
            min: 0.0,
            max: 0.0,
            step: 0.0,
            place: 0,
            places: 0,
            actions: Vec::new(),
            kids: 0,
        }
    }

    fn numbers(&self) -> (f64, f64, f64, f64, u32) {
        (self.value, self.min, self.max, self.step, self.flags & HAS_VALUE)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub index: u32,
    pub what: u32,
    pub flags: u32,
}

#[derive(Clone, Copy, Default)]
struct Span {
    id: u64,
    from: u32,
    length: u32,
    is_spoken: bool,
    is_leaving: bool,
    inherited: u8,
    state: Option<(Role, bool, bool)>,
}

struct Watched {
    item: u32,
    id: u64,
    state: u32,
}

#[derive(Clone, Copy, PartialEq)]
enum Named {
    Role(Role),
    WithChildren(Role),
    TextValue,
    Nothing,
}

impl Named {
    fn role(self) -> Option<Role> {
        match self {
            Named::Role(role) | Named::WithChildren(role) => Some(role),
            Named::TextValue => Some(Role::Text),
            Named::Nothing => None,
        }
    }
}

fn named(role: &str) -> Option<Named> {
    Some(match role {
        "button" | "menuItem" => Named::Role(Role::Button),
        "buttonWithChildren" => Named::WithChildren(Role::Button),
        "checkBox" | "checkbox" => Named::Role(Role::CheckBox),
        "switch" => Named::Role(Role::Switch),
        "radioButton" | "radio" => Named::Role(Role::RadioButton),
        "staticText" | "text" | "sensitive" => Named::Role(Role::Text),
        "staticTextValue" => Named::TextValue,
        "heading" => Named::Role(Role::Heading),
        "link" => Named::Role(Role::Link),
        "image" => Named::Role(Role::Image),
        "slider" => Named::Role(Role::Slider),
        "comboBox" | "popUpButton" => Named::Role(Role::ComboBox),
        "levelIndicator" | "progressIndicator" => Named::Role(Role::Progress),
        "group" => Named::Role(Role::Group),
        "groupWithChildren" | "tabGroup" => Named::WithChildren(Role::Group),
        "none" => Named::Nothing,
        _ => return None,
    })
}

pub fn is_role(name: &str) -> bool {
    name.is_empty() || named(name).is_some()
}

#[derive(Default)]
pub(super) struct Facts {
    label: Option<Rc<str>>,
    named: Option<Named>,
    holds_tabs: bool,
    value: Option<Value>,
    help: Option<Rc<str>>,
    selected: Option<bool>,
    names: Vec<Rc<str>>,
    taps: bool,
    presses: bool,
    holds: bool,
    changes: bool,
    menu: bool,
    has_names: bool,
    is_header: bool,
}

impl Facts {
    pub(super) fn of(document: &Document, items: &Items, item: u32) -> Facts {
        let mut facts = Facts::default();
        let node = &document.nodes[items.node(item) as usize];
        facts.taps = node.kind == NodeKind::Button;
        let own = items.values(item);
        let mut k = 0;
        for p in &node.props {
            let value = match &p.value {
                PropValue::Constant(c) => Some(c),
                PropValue::Expr(_) | PropValue::Binding(_) => {
                    k += 1;
                    facts.changes |= p.key == PropKey::Binding && matches!(p.value, PropValue::Binding(_));
                    own.get(k - 1)
                }
                PropValue::Action(_) => {
                    match p.key {
                        PropKey::OnTap => facts.taps = true,
                        PropKey::OnAccessibilityPress => facts.presses = true,
                        PropKey::OnLongPress => facts.holds = true,
                        PropKey::OnChange => facts.changes = true,
                        PropKey::OnMenu => facts.menu = true,
                        PropKey::OnAccessibilityAction => facts.has_names = true,
                        _ => {}
                    }
                    None
                }
            };
            let Some(value) = value.filter(|v| !v.is_null()) else { continue };
            let text = || match value {
                Value::String(s) => s.clone(),
                v => v.text().into(),
            };
            match p.key {
                PropKey::AccessibilityLabel => facts.label = Some(text()).filter(|t| !t.is_empty()),
                PropKey::AccessibilityRole => {
                    let name = value.as_str().unwrap_or("");
                    facts.named = named(name);
                    facts.holds_tabs = name == "tabGroup";
                }
                PropKey::AccessibilityValue => facts.value = Some(value.clone()),
                PropKey::AccessibilityHelp => facts.help = Some(text()).filter(|t| !t.is_empty()),
                PropKey::AccessibilitySelected => facts.selected = Some(value.is_truthy()),
                PropKey::AccessibilityAction => match value.as_list() {
                    Some(names) => facts.names.extend(names.iter().map(|n| Rc::from(n.text()))),
                    None => facts.names.push(text()),
                },
                PropKey::Section => facts.is_header |= value.is_truthy(),
                PropKey::Sticky => facts.is_header |= value.is_truthy(),
                _ => {}
            }
        }
        if !facts.has_names {
            facts.names.clear();
        }
        facts
    }

    pub(super) fn actions(&self) -> impl Iterator<Item = (usize, &Rc<str>)> {
        self.names.iter().enumerate().filter(|(_, name)| !name.is_empty())
    }

    fn acts(&self) -> bool {
        self.taps || self.holds || self.presses
    }

    pub(super) fn are_of_an_empty_text(&self, look: &Look) -> bool {
        let Content::Text(text) = &look.content else { return false };
        let has_actions = self.actions().next().is_some() || look.swipes().next().is_some();
        self.label.is_none() && self.value.is_none() && !self.acts() && !has_actions && words(text).is_empty()
    }

    fn role(&self) -> Option<Role> {
        self.named?.role()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Gathers {
    Nothing,
    Words,
    WordsAndChildren,
}

#[derive(Clone, Copy)]
struct Around {
    start: u32,
    was: u32,
    spoken: u32,
    gatherer: u32,
    tapped: u32,
    is_mute: bool,
    menu: bool,
    is_list: bool,
    tabs: bool,
}

struct Open {
    until: u32,
    entry: u32,
    is_spoken: bool,
    facts: Facts,
    gathers: Gathers,
    default: Role,
    parts: u32,
    help: Option<Rc<str>>,
    state: Option<(Role, bool, bool)>,
    inherited: u8,
    inner: Around,
}

#[derive(Default)]
pub struct Speech {
    list: Vec<Spoken>,
    before: Vec<Spoken>,
    changes: Vec<Change>,
    gone: Vec<(u64, u32)>,
    spans: Vec<Span>,
    marked: Vec<bool>,
    watched: Vec<Watched>,
    open: Vec<Open>,
    parts: Vec<Rc<str>>,
    made: Vec<(u32, u32)>,
    top: u64,
    pub(super) places: Places,
    radios: Vec<Radio>,
    edited: bool,
    ways: Vec<Ways>,
    words: Words,
    renamed: bool,
    search: Search,
    held: u64,
}

struct Scene<'a> {
    document: &'a Document,
    items: &'a Items,
    drawing: &'a Drawing,
    layout: &'a Layout,
}

fn mix(hash: u64, id: u64, part: u32) -> u64 {
    (hash ^ id ^ (u64::from(part) << 40)).wrapping_mul(0x0100_0000_01b3).rotate_left(5)
}

fn trimmed(text: &Rc<str>) -> Rc<str> {
    let short = text.trim();
    if short.len() == text.len() { text.clone() } else { short.into() }
}

fn is_chevron(text: &str) -> bool {
    matches!(text.trim(), ">" | "›" | "→" | "❯")
}

fn is_icon(text: &str) -> bool {
    let mut letters = text.chars().filter(|c| !c.is_whitespace()).peekable();
    letters.peek().is_some()
        && letters
            .all(|c| matches!(c, '\u{E000}'..='\u{F8FF}' | '\u{F0000}'..='\u{FFFFD}' | '\u{100000}'..='\u{10FFFD}'))
}

fn without_chevron(text: &str) -> &str {
    let mut short = text.trim();
    while let Some(left) = short.strip_suffix(['>', '›', '→', '❯']).filter(|s| !s.is_empty()) {
        short = left.trim();
    }
    short
}

fn plain(text: Rc<str>) -> Rc<str> {
    let short = without_chevron(&text);
    if short.len() == text.len() { text } else { short.into() }
}

fn words(text: &Text) -> Rc<str> {
    match &text.runs[..] {
        [run] => trimmed(&run.text),
        runs => {
            let whole: String = runs.iter().map(|r| &*r.text).collect();
            whole.trim().into()
        }
    }
}

fn link_words(text: &Text, start: u32) -> Rc<str> {
    let after = links(text).find(|&l| l > start).map_or(text.runs.len(), |l| l as usize);
    let runs = &text.runs[start as usize..after];
    let length = runs.iter().take_while(|r| r.flags & crate::drawing::RUN_LINK != 0).count();
    match &runs[..length] {
        [run] => run.text.clone(),
        runs => runs.iter().map(|r| &*r.text).collect::<String>().into(),
    }
}

fn only_link(text: &Text) -> Option<u32> {
    let mut all = links(text);
    let link = all.next().filter(|_| all.next().is_none())?;
    let around = text.runs.iter().filter(|r| r.flags & crate::drawing::RUN_LINK == 0);
    let is_whole = around.map(|r| r.text.trim()).all(str::is_empty);
    (is_whole && !words(text).is_empty()).then_some(link)
}

fn watched_state(look: &Look, layout: &Layout, item: u32) -> u32 {
    match &look.content {
        Content::Scroll(s) if s.flags & SCROLL_PAGES != 0 => layout.selected_child(item).map_or(0, |c| c + 1),
        _ => u32::from(layout.overflows(item)),
    }
}

impl Speech {
    pub fn entries(&self) -> &[Spoken] {
        &self.list
    }

    pub fn changes(&self) -> &[Change] {
        &self.changes
    }

    pub fn gone(&self) -> &[(u64, u32)] {
        &self.gone
    }

    pub fn edited(&self) -> bool {
        self.edited
    }

    pub(super) fn settle(&mut self) {
        self.changes.clear();
        self.gone.clear();
        self.edited = false;
    }

    pub(super) fn stop(&mut self) {
        self.gone.extend(self.list.drain(..).map(|s| (s.id, s.part)));
        self.spans.clear();
        self.watched.clear();
        self.changes.push(Change { index: NO_INDEX, what: CHILDREN, flags: 0 });
        self.edited = true;
        self.top = 0;
    }

    pub(super) fn forget_words(&mut self) {
        self.words = Words::default();
    }

    pub(super) fn ways_of(&self, item: u32, id: u64) -> u8 {
        let found = self.ways.binary_search_by_key(&item, |w| w.item).ok().map(|at| self.ways[at]);
        found.filter(|w| w.id == id).map_or(0, |w| w.ways)
    }

    fn mark_moved(&mut self, drawing: &Drawing, found: Option<&mut Vec<Ways>>) {
        let mut ways = mem::take(&mut self.ways);
        let renamed = mem::take(&mut self.renamed);
        if let Some(other) = found {
            mem::swap(&mut ways, other);
            if ways != *other {
                for (one, two) in [(&ways, &*other), (&*other, &ways)] {
                    let is_in_two =
                        |w: &Ways| two.binary_search_by_key(&w.item, |o| o.item).is_ok_and(|at| two[at] == *w);
                    self.mark_rows(drawing, one.iter().filter(|w| !is_in_two(w)));
                }
            }
        }
        if renamed {
            self.mark_rows(drawing, ways.iter());
        }
        self.ways = ways;
    }

    fn mark_rows<'a>(&mut self, drawing: &Drawing, rows: impl Iterator<Item = &'a Ways>) {
        for at in rows.filter_map(|w| drawing.position(w.item, w.id)) {
            self.mark(drawing.entries(), at);
        }
    }

    fn mark(&mut self, entries: &[Entry], position: u32) {
        let mut at = position;
        while at != NO_ITEM && !mem::replace(&mut self.marked[at as usize], true) {
            at = entries[at as usize].parent;
        }
    }

    fn update(&mut self, scene: &Scene, heard: &[u32], ways: Option<&mut Vec<Ways>>) -> bool {
        self.settle();
        let (drawing, items) = (scene.drawing, scene.items);
        let entries = drawing.entries();
        self.marked.clear();
        self.marked.resize(entries.len(), false);
        for &item in heard {
            if items.has(item)
                && let Some(at) = drawing.position(item, items.id(item))
            {
                let is_scroll = matches!(drawing.look(&entries[at as usize]).content, Content::Scroll(_));
                let its_list =
                    at + u32::from(is_scroll && entries.get(at as usize + 1).is_some_and(|e| e.parent == at));
                self.mark(entries, its_list);
            }
        }
        for &(at, what) in drawing.changes() {
            if what & (CHANGE_ADDED | CHANGE_CHILDREN | CHANGE_CONTENT) != 0 {
                self.mark(entries, at);
            }
            if what & CHANGE_ADDED != 0
                && let Some(span) = self.spans.get_mut(entries[at as usize].item as usize)
            {
                *span = Span::default();
            }
        }
        if drawing.restructured() {
            for (at, e) in entries.iter().enumerate() {
                let is_leaving = drawing.leaving(e);
                let was = self.spans.get(e.item as usize).filter(|s| s.id == e.id).is_some_and(|s| s.is_leaving);
                if is_leaving != was
                    && !(is_leaving && e.parent != NO_ITEM && drawing.leaving(&entries[e.parent as usize]))
                {
                    self.mark(entries, at as u32);
                }
            }
        }
        let mut watched = mem::take(&mut self.watched);
        watched.retain_mut(|w| {
            let Some(at) = drawing.position(w.item, w.id) else { return false };
            if drawing.leaving(&entries[at as usize]) {
                return false;
            }
            let state = watched_state(drawing.look(&entries[at as usize]), scene.layout, w.item);
            if mem::replace(&mut w.state, state) != state {
                self.mark(entries, at);
            }
            true
        });
        self.watched = watched;
        self.mark_moved(drawing, ways);
        let changes =
            drawing.restructured() || self.marked.first() == Some(&true) || entries.is_empty() != self.list.is_empty();
        if changes {
            self.rebuild(scene);
        }
        changes
    }

    fn rebuild(&mut self, scene: &Scene) {
        self.before = mem::replace(&mut self.list, mem::take(&mut self.before));
        self.list.clear();
        self.made.clear();
        let entries = scene.drawing.entries();
        let mut e = 0;
        loop {
            while self.open.last().is_some_and(|o| e >= o.until) {
                self.close(scene);
            }
            let Some(entry) = entries.get(e as usize) else { break };
            e = self.visit(scene, e, entry);
        }
        self.compare();
    }

    fn visit(&mut self, scene: &Scene, e: u32, entry: &Entry) -> u32 {
        let &Scene { document, items, drawing, layout } = scene;
        let entries = drawing.entries();
        let item = entry.item as usize;
        if self.spans.len() <= item {
            self.spans.resize(item + 1, Span::default());
        }
        let is_leaving = drawing.leaving(entry);
        if is_leaving || off_page(drawing, layout, e) {
            self.spans[item] = Span { id: if is_leaving { entry.id } else { 0 }, is_leaving, ..Span::default() };
            return entry.end;
        }
        let around = self.open.last().map(|o| o.inner);
        let start = self.list.len() as u32;
        let gatherer = around.map_or(NO_INDEX, |o| o.gatherer);
        let exposed = gatherer != NO_INDEX && self.open[gatherer as usize].gathers == Gathers::WordsAndChildren;
        let span = self.spans[item];
        let was = if span.id == entry.id && !span.is_leaving {
            match around {
                Some(o) if o.was != NO_INDEX => o.was + span.from,
                Some(_) => NO_INDEX,
                None => span.from,
            }
        } else {
            NO_INDEX
        };
        let from = start - around.map_or(0, |o| o.start);
        let around_spoken = around.map_or(NO_INDEX, |o| o.spoken);
        let inherited = u8::from(around.is_some_and(|o| o.menu))
            | u8::from(around.is_some_and(|o| o.tabs)) << 1
            | u8::from(around.is_some_and(|o| o.tapped != NO_INDEX)) << 2
            | u8::from(gatherer != NO_INDEX) << 3
            | u8::from(exposed) << 4;
        let can_keep = !self.marked[e as usize] && span.inherited == inherited;
        if was != NO_INDEX && can_keep && (gatherer == NO_INDEX || (span.is_spoken && !exposed)) {
            self.keep(was, span.length, around_spoken);
            self.spans[item].from = from;
            self.pass_on(span.state);
            return entry.end;
        }
        let look = drawing.look(entry);
        let facts = Facts::of(document, items, entry.item);
        if facts.named == Some(Named::Nothing) {
            self.spans[item] = Span::default();
            return entry.end;
        }
        let kind = document.nodes[items.node(entry.item) as usize].kind;
        let is_list = matches!(kind, NodeKind::List | NodeKind::Hlist);
        let is_row = around.is_some_and(|o| o.is_list) && {
            let list = entries_item(drawing, entry.parent);
            let mut at = entry.item;
            loop {
                at = items.parent(at);
                if at == NO_ITEM || at == list {
                    break false;
                }
                if items.is_row(at) {
                    break true;
                }
            }
        };
        let tapped = around.map_or(NO_INDEX, |o| o.tapped);
        let is_under = gatherer != NO_INDEX && !exposed;
        let moves = self.ways_of(entry.item, entry.id) & (BACK | AHEAD) != 0;
        let row_stop = drawing.is_row_stop(entry.item);
        let has_actions = moves || row_stop || facts.actions().next().is_some() || look.swipes().next().is_some();
        let says_state = facts.role().is_some_and(Role::is_state);
        let gives_state = !facts.acts()
            && tapped != NO_INDEX
            && (says_state || matches!(&look.content, Content::Control(c) if c.kind.flips()));
        let mut gathers = Gathers::Words;
        let default;
        let mut is_spoken = facts.acts() || has_actions;
        match &look.content {
            Content::Control(c) => {
                gathers = Gathers::Nothing;
                is_spoken = !gives_state;
                default = match c.kind {
                    ControlKind::Switch => Role::Switch,
                    ControlKind::CheckBox => Role::CheckBox,
                    ControlKind::RadioButton => Role::RadioButton,
                    ControlKind::Slider => Role::Slider,
                    ControlKind::Segments => Role::Group,
                    ControlKind::ComboBox => Role::ComboBox,
                    _ => Role::Progress,
                };
            }
            Content::Field(_) => {
                gathers = Gathers::Nothing;
                is_spoken = true;
                default = Role::Field;
            }
            Content::Content { .. } => {
                gathers = Gathers::Nothing;
                is_spoken = true;
                default = Role::Content;
            }
            _ if is_list => {
                gathers = Gathers::Nothing;
                is_spoken = true;
                default = Role::List;
            }
            content => {
                let is_text = matches!(content, Content::Text(_));
                let is_image = matches!(content, Content::Image { .. });
                let says_role = facts.named.is_some();
                is_spoken |= is_row || (!is_under && !gives_state && (says_role || is_text));
                is_spoken |= !is_under && is_image && facts.label.is_some();
                is_spoken |= says_state && !gives_state;
                default = if is_row && facts.is_header {
                    Role::Heading
                } else if is_row {
                    Role::Row
                } else if facts.taps || facts.presses {
                    Role::Button
                } else if is_text {
                    Role::Text
                } else if is_image {
                    Role::Image
                } else {
                    Role::Group
                };
                if matches!(facts.named, Some(Named::WithChildren(_))) {
                    gathers = Gathers::WordsAndChildren;
                }
                if let Content::Scroll(s) = content {
                    self.watch(entry, watched_state(look, layout, entry.item));
                    let holds_list = drawing.entries().get(e as usize + 1).is_some_and(|kid| {
                        kid.parent == e
                            && kid.end == entry.end
                            && matches!(
                                document.nodes[items.node(kid.item) as usize].kind,
                                NodeKind::List | NodeKind::Hlist
                            )
                    });
                    let scrolls = s.flags & SCROLL_PAGES == 0 && layout.overflows(entry.item);
                    if !is_spoken && !is_under && scrolls && !holds_list {
                        is_spoken = true;
                        gathers = Gathers::Nothing;
                    }
                }
            }
        }
        let was_spoken = if span.is_spoken { was } else { NO_INDEX };
        let menu = if facts.menu && look.flags & IS_DISABLED == 0 {
            true
        } else {
            !facts.has_names && around.is_some_and(|o| o.menu)
        };
        let is_mute = around.is_some_and(|o| o.is_mute);
        let tabs = facts.holds_tabs || around.is_some_and(|o| o.tabs);
        let mut mutes = is_mute;
        if gatherer != NO_INDEX && !is_mute && (!is_spoken || exposed) {
            let g = &mut self.open[gatherer as usize];
            if g.help.is_none() {
                g.help.clone_from(&facts.help);
            }
            if let Some(label) = &facts.label {
                self.parts.push(label.clone());
                mutes = true;
            } else if let Content::Text(text) = &look.content {
                let said = words(text);
                if !said.is_empty() {
                    self.parts.push(said);
                }
            }
        }
        let state = gives_state.then(|| {
            let (own, mixed) = match &look.content {
                Content::Control(c) => (c.value != 0.0, c.mixed),
                _ => (facts.value.as_ref().map_or(facts.selected == Some(true), Value::is_truthy), false),
            };
            let shown = Some(default).filter(|r| r.is_state()).unwrap_or(Role::Switch);
            (facts.role().filter(|r| r.is_state()).unwrap_or(shown), own, mixed)
        });
        let mut spoken = around_spoken;
        if is_spoken {
            let link = match &look.content {
                Content::Text(text) if !facts.acts() && facts.named.is_none() && !is_row && !has_actions => {
                    only_link(text)
                }
                _ => None,
            };
            if !moves && !row_stop && facts.are_of_an_empty_text(look) {
                self.spans[item] = Span { id: entry.id, from, length: 0, inherited, ..Span::default() };
                return entry.end;
            }
            let mut said = Spoken::new(
                entry,
                link.unwrap_or(WHOLE),
                around_spoken,
                if link.is_some() { Role::Link } else { default },
            );
            self.describe(&mut said, &facts, look, (menu, row_stop));
            if row_stop && look.flags & IS_DISABLED == 0 && tap_around(document, items, drawing, entry.item).is_some() {
                said.flags |= PRESS;
            }
            if is_list
                && entry.parent != NO_ITEM
                && let around = &entries[entry.parent as usize]
                && self.list.get(around_spoken as usize).is_none_or(|s| s.id != around.id)
                && matches!(drawing.look(around).content, Content::Scroll(_))
            {
                let around = Facts::of(document, items, around.item);
                for (own, outer) in [(&mut said.label, around.label), (&mut said.help, around.help)] {
                    if own.is_empty() {
                        *own = outer.unwrap_or_else(empty);
                    }
                }
            }
            spoken = start;
            self.list.push(said);
            let old = if was_spoken != NO_INDEX && link.is_some() {
                self.find(was, span.length, entry.id, link.unwrap_or(WHOLE))
            } else {
                was_spoken
            };
            self.made.push((start, old));
            if let Content::Control(c) = &look.content
                && c.kind == ControlKind::Segments
            {
                let old = (was, span.length);
                self.add_titles(entry, c, &facts, look, tabs, old);
            }
        }
        if let Content::Text(text) = &look.content
            && (!is_spoken || self.list[start as usize].role != Role::Link || facts.named.is_some())
        {
            for part in links(text) {
                let mut said = Spoken::new(entry, part, spoken, Role::Link);
                said.label = trimmed(&link_words(text, part));
                said.flags = link_flags(look, menu);
                let old = if was == NO_INDEX { NO_INDEX } else { self.find(was, span.length, entry.id, part) };
                self.made.push((self.list.len() as u32, old));
                self.list.push(said);
            }
        }
        let at = self.open.len() as u32;
        let gathers = if is_spoken { gathers } else { Gathers::Nothing };
        let own_gatherer = match (is_spoken, gathers) {
            (true, Gathers::Nothing) => NO_INDEX,
            (true, _) => at,
            _ => gatherer,
        };
        let mut parts = self.parts.len() as u32;
        if is_spoken
            && gathers != Gathers::Nothing
            && let Content::Text(text) = &look.content
            && (facts.label.is_none() || facts.named == Some(Named::TextValue))
        {
            let said = words(text);
            if !said.is_empty() {
                self.parts.push(said);
            }
        }
        if !is_spoken {
            parts = NO_INDEX;
        }
        let inner = Around {
            start,
            was,
            spoken,
            gatherer: own_gatherer,
            tapped: if is_spoken && facts.taps { at } else { tapped },
            is_mute: mutes && !is_spoken,
            menu,
            is_list,
            tabs,
        };
        self.open.push(Open {
            until: entry.end,
            entry: e,
            is_spoken,
            facts,
            gathers,
            default,
            parts,
            help: None,
            state,
            inherited,
            inner,
        });
        e + 1
    }

    fn pass_on(&mut self, state: Option<(Role, bool, bool)>) {
        if let (Some(state), Some(open)) = (state, self.open.last_mut()) {
            open.state.get_or_insert(state);
        }
    }

    fn watch(&mut self, entry: &Entry, state: u32) {
        match self.watched.iter_mut().find(|w| w.item == entry.item) {
            Some(w) => *w = Watched { item: entry.item, id: entry.id, state },
            None => self.watched.push(Watched { item: entry.item, id: entry.id, state }),
        }
    }

    fn keep(&mut self, from: u32, length: u32, parent: u32) {
        let start = self.list.len() as u32;
        for old in &mut self.before[from as usize..(from + length) as usize] {
            let blank = Spoken::new(&Entry { item: 0, id: 0, parent: 0, end: 0 }, WHOLE, 0, Role::Group);
            let mut said = mem::replace(old, blank);
            said.parent =
                if said.parent == NO_INDEX || said.parent < from { parent } else { said.parent - from + start };
            said.end = said.end - from + start;
            self.list.push(said);
        }
    }

    fn find(&self, from: u32, length: u32, id: u64, part: u32) -> u32 {
        let range = from as usize..(from + length) as usize;
        let found = self.before[range].iter().position(|s| s.id == id && s.part == part);
        found.map_or(NO_INDEX, |at| from + at as u32)
    }

    fn describe(&self, said: &mut Spoken, facts: &Facts, look: &Look, (menu, row_stop): (bool, bool)) {
        let is_disabled = look.flags & IS_DISABLED != 0;
        let mut flags = 0;
        let switches = matches!(&look.content, Content::Control(c) if (c.kind.flips() || c.kind == ControlKind::ComboBox) && facts.changes);
        if !is_disabled && (facts.acts() && said.role != Role::Field || switches || said.role == Role::Link) {
            flags |= PRESS;
        }
        if menu {
            flags |= MENU;
        }
        if is_disabled {
            flags |= DISABLED;
        }
        let is_text = matches!(look.content, Content::Text(_));
        if look.flags & TAKES_FOCUS != 0 && (!is_text || row_stop || facts.acts() || said.part != WHOLE) {
            flags |= FOCUSABLE;
        }
        if let Some(selected) = facts.selected {
            flags |= SELECTABLE | if selected { SELECTED } else { 0 };
        }
        match &look.content {
            Content::Control(c) => {
                match c.kind {
                    ControlKind::RadioButton => {
                        flags |= SELECTABLE | if c.value != 0.0 { SELECTED } else { 0 };
                    }
                    ControlKind::Switch | ControlKind::CheckBox => {
                        flags |= toggled(c.value != 0.0, c.mixed);
                    }
                    ControlKind::Slider | ControlKind::Progress => {
                        flags |= HAS_VALUE;
                        (said.value, said.min, said.max) = (c.value, c.min, c.max);
                        if c.kind == ControlKind::Slider {
                            said.step = super::focus::slider_step(c);
                        }
                    }
                    ControlKind::Segments | ControlKind::ComboBox => {
                        let chosen = (c.value >= 0.0).then_some(c.value as usize);
                        if let Some(title) = chosen.and_then(|i| c.titles.get(i)) {
                            said.value_text = title.clone();
                        }
                    }
                    ControlKind::Spinner => {}
                }
                if facts.value.is_some() {
                    said.value_text = value_text(facts);
                }
            }
            Content::Field(f) => {
                said.label = f.placeholder.clone();
                if !f.secret {
                    said.value_text = f.text.clone();
                }
            }
            Content::Content { .. } => said.value_text = value_text(facts),
            _ => {}
        }
        if let Some(label) = &facts.label {
            said.label = label.clone();
        }
        if let Some(help) = &facts.help {
            said.help = help.clone();
        }
        if let Some(role) = facts.role() {
            said.role = role;
        }
        if !is_disabled {
            said.actions.extend(facts.actions().map(|(_, name)| name.clone()));
            said.actions.extend(look.swipes().map(|a| a.title.clone()));
            if said.part == WHOLE {
                said.actions.extend(self.words.actions(self.ways_of(said.item, said.id)).cloned());
            }
        }
        said.flags = flags;
    }

    fn add_titles(&mut self, entry: &Entry, c: &Control, facts: &Facts, look: &Look, tabs: bool, old: (u32, u32)) {
        let parent = self.list.len() as u32 - 1;
        let is_disabled = look.flags & IS_DISABLED != 0;
        for (i, title) in c.titles.iter().enumerate() {
            let part = i as u32;
            let mut said = Spoken::new(entry, part, parent, if tabs { Role::Tab } else { Role::RadioButton });
            said.label = title.clone();
            said.flags = SELECTABLE;
            if c.value as i64 == i as i64 && c.value > -1.0 {
                said.flags |= SELECTED;
            }
            if is_disabled {
                said.flags |= DISABLED;
            } else if facts.changes {
                said.flags |= PRESS;
            }
            let old = if old.0 == NO_INDEX { NO_INDEX } else { self.find(old.0, old.1, entry.id, part) };
            self.made.push((self.list.len() as u32, old));
            self.list.push(said);
        }
    }

    fn close(&mut self, scene: &Scene) {
        let Some(open) = self.open.pop() else { return };
        let entry = &scene.drawing.entries()[open.entry as usize];
        let end = self.list.len() as u32;
        let (is_spoken, start) = (open.is_spoken, open.inner.start);
        if is_spoken {
            let at = start as usize;
            self.finish(at, &open);
            let ways = self.ways_of(entry.item, entry.id);
            let said = &mut self.list[at];
            if said.help.is_empty()
                && let Some(help) = self.words.help(ways)
            {
                said.help = help.clone();
            }
            self.parts.truncate(open.parts as usize);
            let mut k = at + 1;
            while k < end as usize {
                let said = &mut self.list[k];
                if said.end == 0 {
                    said.end = k as u32 + 1;
                }
                k = said.end as usize;
            }
            self.list[at].end = end;
        } else {
            for k in start..end {
                let said = &mut self.list[k as usize];
                if said.end == 0 {
                    said.end = k + 1;
                }
            }
        }
        let state = open.state.filter(|_| !(is_spoken && open.facts.taps));
        let from = start - self.open.last().map_or(0, |o| o.inner.start);
        self.spans[entry.item as usize] = Span {
            id: entry.id,
            from,
            length: end - start,
            is_spoken,
            is_leaving: false,
            inherited: open.inherited,
            state,
        };
        self.pass_on(state);
    }

    fn finish(&mut self, at: usize, open: &Open) {
        let facts = &open.facts;
        let said = &mut self.list[at];
        if open.gathers == Gathers::Nothing {
            return;
        }
        let parts = &self.parts[open.parts as usize..];
        if facts.named == Some(Named::TextValue) {
            said.value_text = if facts.value.is_some() { value_text(facts) } else { parts.join(", ").into() };
            return;
        }
        if said.help.is_empty()
            && let Some(help) = &open.help
        {
            said.help = help.clone();
        }
        let extras = match (&facts.label, parts.iter().position(|p| !is_icon(p))) {
            (None, Some(first)) => {
                said.label = parts[first].clone();
                &parts[first + 1..]
            }
            _ => &[],
        };
        let state = open.state.filter(|_| facts.taps && facts.named.is_none());
        if let Some((role, _, _)) = state
            && open.default != Role::Row
        {
            said.role = role;
        }
        let state_role = if said.role.is_state() { Some(said.role) } else { state.map(|s| s.0) };
        let joined = || {
            let mut left = extras.iter().filter(|p| !is_chevron(p) && !is_icon(p));
            match (left.next(), left.next()) {
                (None, _) => empty(),
                (Some(one), None) => one.clone(),
                (Some(one), Some(two)) => {
                    let rest = left.fold(format!("{one}, {two}"), |all, p| all + ", " + p);
                    rest.into()
                }
            }
        };
        if let Some(role) = state_role {
            let (on, mixed) = match &facts.value {
                Some(value) => (value.is_truthy(), false),
                None => state.map_or((facts.selected == Some(true), false), |s| (s.1, s.2)),
            };
            said.flags |= match role {
                Role::RadioButton => SELECTABLE | if on { SELECTED } else { 0 },
                _ => toggled(on, mixed),
            };
            let more = match &facts.value {
                Some(Value::String(s)) => s.clone(),
                _ => joined(),
            };
            if said.role == Role::Row {
                said.value_text = plain(more);
            } else if said.label.is_empty() {
                said.label = more;
            } else if !more.is_empty() {
                said.label = format!("{}, {more}", said.label).into();
            }
        } else if facts.value.is_some() {
            said.value_text = plain(value_text(facts));
        } else {
            said.value_text = plain(joined());
        }
        if !matches!(said.role, Role::Text | Role::Heading | Role::Link) {
            said.label = plain(mem::replace(&mut said.label, empty()));
        }
    }

    fn compare(&mut self) {
        let kids = |list: &[Spoken], from: u32, to: u32| {
            let mut hash = 1;
            let mut k = from;
            while k < to {
                let said = &list[k as usize];
                hash = mix(hash, said.id, said.part);
                k = said.end;
            }
            hash
        };
        for &(at, _) in &self.made {
            let end = self.list[at as usize].end;
            self.list[at as usize].kids = kids(&self.list, at + 1, end);
        }
        for &(at, was) in &self.made {
            if was == NO_INDEX {
                self.changes.push(Change { index: at, what: ADDED, flags: 0 });
                continue;
            }
            let new = &self.list[at as usize];
            let old = &mut self.before[was as usize];
            let mut what = 0;
            let mut flags = 0;
            if old.label != new.label || old.help != new.help {
                what |= NAME;
            }
            if old.value_text != new.value_text || old.numbers() != new.numbers() {
                what |= VALUE;
            }
            if old.flags != new.flags || old.role != new.role || old.actions != new.actions {
                what |= STATE;
                flags = old.flags ^ new.flags;
            }
            if old.kids != new.kids {
                what |= CHILDREN;
            }
            if what != 0 {
                self.changes.push(Change { index: at, what, flags });
            }
            old.id = 0;
        }
        self.gone.extend(self.before.iter().filter(|s| s.id != 0).map(|s| (s.id, s.part)));
        let top = kids(&self.list, 0, self.list.len() as u32);
        if top != self.top {
            self.changes.push(Change { index: NO_INDEX, what: CHILDREN, flags: 0 });
        }
        self.top = top;
        self.edited = !self.changes.is_empty() || !self.gone.is_empty();
        self.before.clear();
    }

    pub(super) fn list_at(&self, document: &Document, items: &Items, at: usize) -> Option<u32> {
        let said = &self.list[at];
        let kind = document.nodes[items.node(said.item) as usize].kind;
        (said.part == WHOLE && matches!(kind, NodeKind::List | NodeKind::Hlist)).then_some(said.item)
    }

    pub(super) fn place_rows(&mut self, items: &Items, at: usize) {
        let Spoken { item: list, end, .. } = self.list[at];
        let mut k = at + 1;
        while k < end as usize {
            let said = &mut self.list[k];
            let is_heading = said.role == Role::Heading;
            let place = if is_heading { (0, 0) } else { self.places.of(items, list, said.item) };
            if (said.place, said.places) != place {
                (said.place, said.places) = place;
                self.edited = true;
            }
            k = said.end as usize;
        }
    }

    pub(super) fn place_radios(&mut self, page: &radios::Page) {
        let mut found = mem::take(&mut self.radios);
        found.clear();
        let entry = |said: &Spoken| {
            let is_one = said.role == Role::RadioButton && said.part == WHOLE && page.can_be_one(said.item);
            let e = page.drawing.position(said.item, said.id).filter(|_| is_one)?;
            (!page.is_in_a_list(e)).then_some(e)
        };
        found.extend(self.list.iter().filter_map(entry).map(|e| Radio::at(e, false)));
        radios::group(page.drawing.entries(), &mut found);
        let mut left = found.iter();
        for said in self.list.iter_mut().filter(|said| entry(said).is_some()) {
            let Some(radio) = left.next() else { break };
            if (said.place, said.places) != (radio.place, radio.places) {
                (said.place, said.places) = (radio.place, radio.places);
                self.edited = true;
            }
        }
        self.radios = found;
    }
}

fn entries_item(drawing: &Drawing, e: u32) -> u32 {
    drawing.entries().get(e as usize).map_or(NO_ITEM, |e| e.item)
}

fn toggled(on: bool, mixed: bool) -> u32 {
    TOGGLE
        | match (mixed, on) {
            (true, _) => MIXED,
            (false, true) => ON,
            (false, false) => 0,
        }
}

fn value_text(facts: &Facts) -> Rc<str> {
    match &facts.value {
        Some(Value::String(s)) => s.clone(),
        Some(v) => v.text().into(),
        None => empty(),
    }
}

fn link_flags(look: &Look, menu: bool) -> u32 {
    let mut flags = if look.flags & IS_DISABLED != 0 { DISABLED } else { PRESS };
    if look.flags & TAKES_FOCUS != 0 {
        flags |= FOCUSABLE;
    }
    if menu {
        flags |= MENU;
    }
    flags
}

impl View {
    pub fn spoken(&self) -> Option<&Speech> {
        self.speech.as_deref()
    }

    pub fn spoken_from_nothing(&mut self) -> Vec<Spoken> {
        if !self.drawing.as_ref().is_some_and(|d| d.1.screen_reader) {
            return Vec::new();
        }
        let mut search = Search::default();
        if self.logic.moves_rows {
            let shows_the_state = !self.needs_update();
            self.find_ways(&mut search, shows_the_state);
        }
        let Some(d) = &self.drawing else { return Vec::new() };
        let mut speech = Speech { ways: search.ways, ..Speech::default() };
        if let Some(known) = &self.speech {
            speech.words = known.words.clone();
        }
        speech.update(&Scene { document: &self.document, items: &self.items, drawing: &d.0, layout: &d.2 }, &[], None);
        self.number_rows(&mut speech);
        speech.list
    }

    pub(super) fn speak(&mut self) {
        let Some(d) = &self.drawing else { return };
        if !d.1.screen_reader {
            self.items.forget_headings();
            match &mut self.speech {
                Some(speech) if !speech.list.is_empty() => {
                    speech.settle();
                    speech.stop();
                }
                _ => self.speech = None,
            }
            return;
        }
        let unspoken = mem::take(&mut self.unspoken);
        let held = self.items.dragged().map_or(0, |(_, row)| self.items.id(row));
        let was_held = mem::replace(&mut self.speech.get_or_insert_default().held, held);
        let moves = unspoken || held != was_held || d.0.restructured();
        let mut search = None;
        if self.logic.moves_rows {
            if self.speech.as_ref().is_none_or(|s| s.words.is_empty()) {
                let words = self.words_for_moving();
                let speech = self.speech.get_or_insert_default();
                (speech.words, speech.renamed) = (words, true);
            }
            if moves {
                let mut found = mem::take(&mut self.speech.get_or_insert_default().search);
                self.find_ways(&mut found, false);
                search = Some(found);
            }
        }
        let Some(d) = &mut self.drawing else { return };
        let (drawing, _, layout) = &mut **d;
        let heard = drawing.take_heard();
        let scene = Scene { document: &self.document, items: &self.items, drawing, layout };
        let speech = self.speech.get_or_insert_default();
        let rebuilt = speech.update(&scene, &heard, search.as_mut().map(|s| &mut s.ways));
        if let Some(search) = search {
            speech.search = search;
        }
        drawing.give_heard(heard);
        if (rebuilt || unspoken)
            && let Some(mut speech) = self.speech.take()
        {
            self.number_rows(&mut speech);
            self.speech = Some(speech);
        }
    }
}
