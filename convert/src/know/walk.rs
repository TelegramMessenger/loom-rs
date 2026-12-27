use loom_compiler::next::syntax::{BinaryOp, Name, UnaryOp};

use super::colors::Seen;
use super::ty::{Field, Ty};
use super::{Know, Owner, Slot, SlotKind, Use, matched_names, path, wants};
use crate::old::tree::{
    Argument, Body, Change, Component, Entry, Expr, ExprKind, For, Function, Handler, If, Into, Item, Local, Modifier,
    Piece, State, Statement, Target, Timer, Value, View, ViewCall, Word,
};

#[derive(Default)]
pub struct Scope {
    pub owner: Owner,
    pub control: Ty,
    pub view: &'static str,
    pub file: usize,
    pub names: Vec<(String, Use)>,
    pub held: Vec<String>,
}

const UNKNOWN: Ty = Ty::Unknown;

impl<'a> Know<'a> {
    pub(super) fn walk(&mut self) {
        self.held.clear();
        self.fields_seen.clear();
        self.slots.iter_mut().for_each(|slot| slot.seen = Seen::default());
        for (file, source) in self.project().sources.iter().enumerate() {
            if source.converted.is_some() {
                continue;
            }
            for item in &source.tree.items {
                self.scope = Scope { file, owner: Owner::Page(file), ..Scope::default() };
                self.item(item);
            }
        }
    }

    fn item(&mut self, item: &'a Item) {
        match item {
            Item::State(state) => {
                self.scope.owner = Owner::State(self.scope.file, state.name.text.clone());
                self.reach();
                self.state(state);
            }
            Item::Handler(handler) => self.handler(handler),
            Item::Function(function) => self.function(function),
            Item::Component(component) => self.component(component),
            Item::View(view) => self.view(view),
            Item::Meta { value, .. } => {
                self.expr(value, &UNKNOWN);
            }
            _ => {}
        }
    }

    pub(super) fn declare(&mut self, name: &'a Name, kind: SlotKind, declared: Option<Ty>) -> usize {
        let key = std::ptr::from_ref(name);
        if let Some(at) = self.by_name.get(&key) {
            return *at;
        }
        let ty = declared.clone().unwrap_or_default();
        let was = declared.clone();
        self.slots.push(Slot {
            name: name.text.clone(),
            file: self.scope.file,
            kind,
            declared,
            ty,
            is_changed: false,
            is_bound: false,
            is_used: false,
            is_colored: false,
            was,
            is_other: false,
            gets_nil: false,
            gets: UNKNOWN,
            wants: UNKNOWN,
            asks: UNKNOWN,
            seen: Seen::default(),
        });
        self.by_name.insert(key, self.slots.len() - 1);
        self.slots.len() - 1
    }

    pub(super) fn bring(&mut self, name: &'a Name, kind: SlotKind, gets: &Ty) -> usize {
        let at = self.declare(name, kind, None);
        self.gets(at, gets);
        self.scope.names.push((name.text.clone(), Use::Slot(at)));
        at
    }

    pub(super) fn gets(&mut self, at: usize, ty: &Ty) {
        self.slots[at].gets = self.slots[at].gets.joined(ty);
    }

    pub(super) fn wants(&mut self, at: usize, ty: &Ty) {
        self.slots[at].wants = self.slots[at].wants.wanted_too(ty);
    }

    fn state_slot(&mut self, file: usize, state: &'a State) -> usize {
        let declared = match self.project().sources[file].converted {
            Some(_) => Some(self.constant(file, &state.name.text)),
            None => state.ty.as_ref().map(|ty| self.named(file, ty, &[])),
        };
        self.declare(&state.name, SlotKind::State(state.word), declared)
    }

    pub(super) fn lookup(&mut self, name: &str) -> Option<Use> {
        if let Some((_, found)) = self.scope.names.iter().rev().find(|(known, _)| known == name) {
            return Some(found.clone());
        }
        let file = self.scope.file;
        if let Some((at, state)) = self.project().state(file, name) {
            return Some(Use::Slot(self.state_slot(at, state)));
        }
        if self.project().sources[file].is_shared
            && let Some((at, state)) = self.project().pages_state(name)
        {
            return Some(Use::Slot(self.state_slot(at, state)));
        }
        if let Some(id) = self.type_id(file, name) {
            return Some(Use::Type(id));
        }
        self.project().alias(file, name).map(Use::File)
    }

    fn state(&mut self, state: &'a State) {
        let slot = self.state_slot(self.scope.file, state);
        let want = self.slot_want(slot);
        let ty = self.expr(&state.first, &want);
        if !state.is_clock() {
            self.gets(slot, &ty);
        }
        if let Some(source) = &state.source {
            let ty = self.expr(source, &want);
            self.gets(slot, &ty);
        }
    }

    fn handler(&mut self, handler: &'a Handler) {
        let file = self.scope.file;
        self.scope.owner = Owner::Handler(file, handler.name.text.clone());
        self.reach().acts = true;
        let event = (file, handler.name.text.clone());
        let sent = self.events.get(&event).cloned().unwrap_or_default();
        let least = self.least.get(&event).copied().unwrap_or_default();
        for (i, name) in handler.names.iter().enumerate() {
            let ty = match (handler.name.text.as_str(), i) {
                ("key" | "keyUp" | "link" | "loadMore", 0) | ("fieldKey", 0 | 1) => Ty::Text,
                ("fieldKey", 2) => Ty::Bool,
                ("key", 1) | ("fieldKey", 3) => Ty::list(Ty::Text),
                _ => match sent.get(i) {
                    Some((_, ty)) if i >= least => Ty::optional(ty.clone()),
                    Some((_, ty)) => ty.clone(),
                    None => UNKNOWN,
                },
            };
            self.bring(name, SlotKind::Parameter, &ty);
        }
        self.statements(&handler.body, &UNKNOWN);
    }

    fn function(&mut self, function: &'a Function) {
        self.scope.owner = Owner::Function(self.scope.file, function.name.text.clone());
        self.reach().acts |= matches!(function.body, Body::Actions(_));
        for parameter in &function.parameters {
            let slot = self.parameter(parameter, &function.generics);
            self.scope.names.push((parameter.name.text.clone(), Use::Slot(slot)));
        }
        let declared = function.result.as_ref().map(|ty| self.named(self.scope.file, ty, &function.generics));
        let want = declared.clone().unwrap_or_default();
        let result = match &function.body {
            Body::Value(value) => self.expr(value, &want),
            Body::Block { lets, value } => {
                for local in lets {
                    self.local(local);
                }
                self.expr(value, &want)
            }
            Body::Actions(body) => self.statements(body, &want),
        };
        let asked = self.asked.get(&std::ptr::from_ref(function)).filter(|ty| ty.plain().is_word());
        let result = asked.map_or(result.clone(), |ty| result.refined(ty.plain()));
        self.results.insert(std::ptr::from_ref(function), declared.filter(Ty::is_known).unwrap_or(result));
    }

    fn parameter(&mut self, parameter: &'a crate::old::tree::Parameter, generics: &[Name]) -> usize {
        let declared = parameter.ty.as_ref().map(|ty| self.named(self.scope.file, ty, generics));
        let slot = self.declare(&parameter.name, SlotKind::Parameter, declared);
        if let Some(default) = &parameter.default {
            let want = self.slot_want(slot);
            let ty = self.expr(default, &want);
            self.gets(slot, &ty);
        }
        slot
    }

    fn component(&mut self, component: &'a Component) {
        self.scope.owner = Owner::Component(self.scope.file, component.name.text.clone());
        self.reach();
        for parameter in &component.parameters {
            let slot = self.parameter(parameter, &[]);
            self.scope.names.push((parameter.name.text.clone(), Use::Slot(slot)));
        }
        self.views(&component.views);
    }

    fn views(&mut self, views: &'a [View]) {
        let depth = self.scope.names.len();
        for view in views {
            self.view(view);
        }
        self.scope.names.truncate(depth);
    }

    fn view(&mut self, view: &'a View) {
        match view {
            View::Call(call) => self.view_call(call),
            View::If(it) => self.branches(it, |know, views| know.views(views)),
            View::For(it) => self.repeat(it),
            View::Let(local) => self.local(local),
            View::Content(_) => {}
            View::Slot(slot) => {
                let given: Vec<(String, Ty)> = slot
                    .arguments
                    .iter()
                    .enumerate()
                    .map(|(i, e)| (argument_name(e, i), self.expr(e, &UNKNOWN)))
                    .collect();
                if let Owner::Component(file, name) = self.scope.owner.clone() {
                    self.fills.insert((file, name, slot.name.text.clone()), given);
                }
                self.views(slot.views.as_deref().unwrap_or_default());
            }
        }
    }

    fn branches<T>(&mut self, it: &'a If<T>, mut walk: impl FnMut(&mut Self, &'a [T])) {
        self.expr(&it.condition, &Ty::Bool);
        let held = self.scope.held.len();
        self.hold(&it.condition);
        walk(self, &it.then);
        self.scope.held.truncate(held);
        if let Some(otherwise) = &it.otherwise {
            walk(self, &otherwise.body);
        }
    }

    pub fn hold(&mut self, condition: &'a Expr) {
        let mut found = Vec::new();
        self.held_by(condition, &mut found);
        self.scope.held.extend(found);
    }

    pub fn held_by(&self, condition: &'a Expr, found: &mut Vec<String>) {
        match &condition.kind {
            ExprKind::Binary(BinaryOp::And, a, b) => {
                self.held_by(a, found);
                self.held_by(b, found);
            }
            _ => found.extend(self.holds(condition).and_then(path)),
        }
    }

    pub fn holds<'e>(&self, condition: &'e Expr) -> Option<&'e Expr> {
        let e = match &condition.kind {
            ExprKind::Binary(BinaryOp::Ne, a, b) if matches!(b.kind, ExprKind::Nil) || self.is_blank(a, b) => a,
            ExprKind::Name(_) | ExprKind::Field { .. } => condition,
            _ => return None,
        };
        let ty = self.ty(e);
        let is_plain = std::ptr::eq(e, condition);
        let holds = matches!(ty, Ty::Optional(_)) && !(is_plain && matches!(ty.plain(), Ty::Bool));
        (holds && path(e).is_some()).then_some(e)
    }

    pub fn is_blank(&self, e: &Expr, blank: &Expr) -> bool {
        blank.text() == Some("")
            && matches!(self.ty(e), Ty::Optional(of) if matches!(*of, Ty::Image | Ty::Font | Ty::Color))
    }

    fn repeat(&mut self, it: &'a For) {
        let of = self.expr(&it.list, &UNKNOWN);
        let item = match of.plain() {
            Ty::Int | Ty::Number => Ty::Int,
            ty => ty.element(),
        };
        let depth = self.scope.names.len();
        let slot = self.bring(&it.item, SlotKind::Item, &item);
        if let Some(index) = &it.index {
            self.bring(index, SlotKind::Index, &Ty::Int);
        }
        if let Some(key) = &it.key {
            let seen = self.slots[slot].seen.clone();
            self.expr(key, &UNKNOWN);
            if key.name() == Some(&it.item.text) {
                self.slots[slot].seen = seen;
            }
        }
        self.views(&it.views);
        for modifier in &it.modifiers {
            self.modifier(modifier);
        }
        self.scope.names.truncate(depth);
        self.see_rows(&it.list, slot);
        let wanted = self.slots[slot].wants.clone();
        let is_list = !of.plain().is_numeric() || matches!(wanted.plain(), Ty::Shape(_));
        if is_list && wanted != UNKNOWN {
            self.want(&it.list, &Ty::list(wanted));
        }
    }

    pub(super) fn local(&mut self, local: &'a Local) {
        let declared = local.ty.as_ref().map(|ty| self.named(self.scope.file, ty, &[]));
        let slot = self.declare(&local.name, SlotKind::Local, declared);
        let want = self.slot_want(slot);
        let ty = self.expr(&local.value, &want);
        self.gets(slot, &ty);
        self.scope.names.push((local.name.text.clone(), Use::Slot(slot)));
    }

    fn view_call(&mut self, call: &'a ViewCall) {
        let scrolls = matches!(call.name.text.as_str(), "ScrollView" | "HScrollView" | "Scroll");
        for modifier in call.modifiers.iter().filter(|modifier| modifier.name.text == "id") {
            if let Some(id) = modifier.arguments.first().and_then(|argument| argument.expr()?.text()) {
                self.has_id(self.scope.file, id, scrolls);
            }
        }
        let at = match &call.file {
            Some(alias) => self.project().alias(self.scope.file, &alias.text),
            None => Some(self.scope.file),
        };
        let found = at.and_then(|at| self.project().component(at, &call.name.text));
        if let Some((file, component)) = found {
            self.component_call(file, component, call);
        } else if let Some((file, component)) = self.project().converted_view(self.scope.file, call) {
            self.converted_view(file, component, call);
            self.slots(file, &component.name.text, call);
        } else {
            for argument in &call.arguments {
                self.view_argument(&call.name.text, argument);
            }
            if let Some(action) = &call.action {
                self.block("onTap", action);
            }
            self.views(call.views.as_deref().unwrap_or_default());
        }
        let control = call.arguments.iter().filter_map(Argument::expr).find(|e| matches!(e.kind, ExprKind::Binding(_)));
        let control = match (call.name.text.as_str(), control) {
            ("TextField" | "SearchField", _) => Ty::Text,
            ("Toggle" | "CheckBox", _) => Ty::Bool,
            ("Slider", _) => Ty::Number,
            ("ComboBox" | "Segments", _) => Ty::Int,
            (_, Some(e)) => self.ty(e),
            (_, None) => UNKNOWN,
        };
        let was = std::mem::replace(&mut self.scope.control, control);
        self.scope.view = match call.name.text.as_str() {
            "VStack" => "HorizontalAlignment",
            "HStack" => "VerticalAlignment",
            _ => "Alignment",
        };
        for modifier in &call.modifiers {
            self.modifier(modifier);
        }
        self.scope.control = was;
    }

    fn view_argument(&mut self, view: &str, argument: &'a Argument) {
        let label = argument.label.as_ref().map(|name| name.text.as_str());
        match &argument.value {
            Value::Actions(body, _) => self.block("onTap", body),
            Value::Expr(e) => {
                let want = match (view, &e.kind) {
                    ("TextField" | "SearchField", ExprKind::Binding(_)) => Ty::Text,
                    ("Toggle" | "CheckBox" | "RadioButton", ExprKind::Binding(_)) => Ty::Bool,
                    ("Slider" | "ScrollView" | "Scroll", ExprKind::Binding(_)) => Ty::Number,
                    _ => wants::view(view, label),
                };
                self.expr(e, &want);
            }
        }
    }

    fn component_call(&mut self, file: usize, component: &'a Component, call: &'a ViewCall) {
        let callee = Owner::Component(file, component.name.text.clone());
        self.reach().calls.insert(callee.clone());
        if file != self.scope.file {
            self.hear_from(callee);
        }
        for (parameter, argument) in
            component.parameters.iter().zip(matched_names(&component.parameters, &call.arguments))
        {
            let declared = parameter.ty.as_ref().map(|ty| self.named(file, ty, &[]));
            let was = std::mem::replace(&mut self.scope.file, file);
            let slot = self.declare(&parameter.name, SlotKind::Parameter, declared);
            self.scope.file = was;
            let Some(Argument { value: Value::Expr(e), .. }) = argument else { continue };
            let want = self.slot_want(slot).plain().clone();
            let ty = self.expr(e, &want);
            if matches!(e.kind, ExprKind::Binding(_)) {
                self.slots[slot].is_bound = true;
            }
            self.gets(slot, &ty);
            if self.slots[slot].is_changed || self.slots[slot].is_bound {
                self.changes(e);
            }
        }
        self.slots(file, &component.name.text, call);
    }

    fn slots(&mut self, file: usize, component: &str, call: &'a ViewCall) {
        if let Some(action) = &call.action {
            self.block("onTap", action);
        }
        let depth = self.scope.names.len();
        for view in call.views.as_deref().unwrap_or_default() {
            let View::Slot(slot) = view else {
                self.view(view);
                continue;
            };
            let key = (file, component.to_owned(), slot.name.text.clone());
            let given = self.fills.get(&key).cloned().unwrap_or_default();
            let inside = self.scope.names.len();
            for (i, e) in slot.arguments.iter().enumerate() {
                let ExprKind::Name(name) = &e.kind else { continue };
                let ty = given.get(i).map(|(_, ty)| ty.clone()).unwrap_or_default();
                self.types.insert(std::ptr::from_ref(e), ty.clone());
                self.scope.names.push((name.clone(), Use::Event("slot", type_key(&ty))));
                self.fill_types.insert((name.clone(), type_key(&ty)), ty);
            }
            self.views(slot.views.as_deref().unwrap_or_default());
            self.scope.names.truncate(inside);
        }
        self.scope.names.truncate(depth);
    }

    pub(super) fn changes(&mut self, e: &'a Expr) {
        let name = match &e.kind {
            ExprKind::Binding(name) => name.text.clone(),
            ExprKind::Name(name) => name.clone(),
            _ => return,
        };
        if let Some(Use::Slot(at)) = self.lookup(&name) {
            self.changed(at);
        }
    }

    fn changed(&mut self, at: usize) {
        self.mark_changed(at);
        if matches!(self.slots[at].kind, SlotKind::State(_)) {
            let reach = self.reach();
            reach.changes.insert(at);
            reach.reads.insert(at);
        }
    }

    pub(super) fn mark_changed(&mut self, at: usize) {
        self.slots[at].is_changed = true;
        if self.project().sources[self.scope.file].is_shared && self.slots[at].file != self.scope.file {
            let name = self.slots[at].name.clone();
            for slot in
                self.slots.iter_mut().filter(|slot| slot.name == name && matches!(slot.kind, SlotKind::State(_)))
            {
                slot.is_changed = true;
            }
        }
    }

    fn modifier(&mut self, modifier: &'a Modifier) {
        let name = modifier.name.text.as_str();
        let mut position = 0;
        for argument in &modifier.arguments {
            let label = argument.label.as_ref().map(|name| name.text.as_str());
            match &argument.value {
                Value::Actions(body, _) => self.block(name, body),
                Value::Expr(e) => {
                    let want = match (name, &e.kind) {
                        ("geometry", _) => Ty::BuiltIn("Frame"),
                        ("fill" | "gradient", _) if label.is_none() && position == 0 => match self.ty(e) {
                            ty if ty.is_numeric() => Ty::Number,
                            _ => Ty::Color,
                        },
                        ("accessibility", _) if label == Some("value") => match self.ty(e) {
                            Ty::Unknown => Ty::Unknown,
                            _ => Ty::Text,
                        },
                        ("align" | "alignment", _) => Ty::BuiltIn(self.scope.view),
                        _ => wants::modifier(name, label, position),
                    };
                    self.expr(e, &want);
                    if name == "geometry" {
                        self.changes(e);
                    }
                    position += usize::from(label.is_none());
                }
            }
        }
        if let Some(views) = &modifier.views {
            self.views(views);
        }
    }

    pub(super) fn block(&mut self, event: &str, body: &'a [Statement]) {
        let depth = self.scope.names.len();
        for (name, _) in wants::event(event) {
            let is_free = !matches!(event, "onTap" | "onMenu" | "onLongPress") || self.lookup(name).is_none();
            if is_free {
                self.scope.names.push(((*name).into(), Use::Event(event_key(event), (*name).into())));
            }
        }
        self.statements(body, &UNKNOWN);
        self.scope.names.truncate(depth);
    }

    pub(super) fn statements(&mut self, body: &'a [Statement], result: &Ty) -> Ty {
        let depth = self.scope.names.len();
        let mut returned = UNKNOWN;
        for statement in body {
            let ty = self.statement(statement, result);
            returned = returned.joined(&ty);
        }
        self.scope.names.truncate(depth);
        returned
    }

    fn statement(&mut self, statement: &'a Statement, result: &Ty) -> Ty {
        match statement {
            Statement::Change { target, change, .. } => self.change(target, change),
            Statement::Cancel { name, .. } => {
                if let Some(Use::Slot(at)) = self.lookup(&name.text) {
                    self.targets.insert(std::ptr::from_ref(name), at);
                    self.wants(at, &Ty::Timer);
                    self.read(at);
                }
            }
            Statement::Emit { name, arguments, .. } => {
                let given: Vec<(String, Ty)> =
                    arguments.iter().enumerate().map(|(i, e)| (argument_name(e, i), self.expr(e, &UNKNOWN))).collect();
                self.reach().sends.insert(name.text.clone());
                self.sent(self.scope.file, &name.text, given);
                if self.has_handler(&name.text) {
                    let handler = Owner::Handler(self.scope.file, name.text.clone());
                    self.reach().calls.insert(handler);
                }
            }
            Statement::Animate { body, .. } => return self.statements(body, result),
            Statement::Timer { into, timer, .. } => self.timer(into, timer),
            Statement::If(it) => {
                let mut all = UNKNOWN;
                self.branches(it, |know, body| {
                    let ty = know.statements(body, result);
                    all = all.joined(&ty);
                });
                return all;
            }
            Statement::Call(e) => {
                self.expr(e, &UNKNOWN);
            }
            Statement::Local(local) => self.local(local),
            Statement::For { item, index, list, body, .. } => {
                let of = self.expr(list, &UNKNOWN);
                let ty = if of.is_numeric() { Ty::Int } else { of.element() };
                let depth = self.scope.names.len();
                self.bring(item, SlotKind::Item, &ty);
                if let Some(index) = index {
                    self.bring(index, SlotKind::Index, &Ty::Int);
                }
                let returned = self.statements(body, result);
                self.scope.names.truncate(depth);
                return returned;
            }
            Statement::Try { body, error, catch, .. } => {
                let first = self.statements(body, result);
                let depth = self.scope.names.len();
                if let Some(error) = error {
                    self.bring(error, SlotKind::Local, &Ty::Text);
                }
                let second = self.statements(catch, result);
                self.scope.names.truncate(depth);
                return first.joined(&second);
            }
            Statement::Return { value, .. } => {
                return value.as_ref().map_or(UNKNOWN, |value| self.expr(value, result));
            }
        }
        UNKNOWN
    }

    pub fn has_handler(&self, name: &str) -> bool {
        let items = &self.project().sources[self.scope.file].tree.items;
        items.iter().any(|item| matches!(item, Item::Handler(handler) if handler.name.text == name))
    }

    fn hear_from(&mut self, callee: Owner) {
        let here = self.scope.file;
        let mut heard = Vec::new();
        for owner in self.reached(&callee).calls.into_iter().chain([callee]) {
            let (Owner::Component(file, _) | Owner::Function(file, _) | Owner::Handler(file, _)) = &owner else {
                continue;
            };
            let Some(reach) = self.reaches.get(&owner).filter(|_| *file != here) else { continue };
            for name in &reach.sends {
                let event = (*file, name.clone());
                let least = self.least.get(&event).copied().unwrap_or_default();
                heard.extend(self.events.get(&event).map(|given| (name.clone(), given.clone(), least)));
            }
        }
        for (name, given, least) in heard {
            self.sent(here, &name, given);
            let known = self.least.entry((here, name)).or_insert(least);
            *known = least.min(*known);
        }
    }

    pub(super) fn sent(&mut self, file: usize, name: &str, given: Vec<(String, Ty)>) {
        let least = self.least.entry((file, name.into())).or_insert(given.len());
        *least = given.len().min(*least);
        let known = self.events.entry((file, name.into())).or_insert_with(|| given.clone());
        for (i, (label, ty)) in given.into_iter().enumerate() {
            match known.get_mut(i) {
                Some((_, all)) => *all = all.joined(&ty),
                None => known.push((label, ty)),
            }
        }
    }

    fn timer(&mut self, into: &'a Into, timer: &'a Timer) {
        if let Some(key) = &timer.key {
            self.expr(key, &Ty::Text);
        }
        self.expr(&timer.seconds, &Ty::Number);
        match into {
            Into::Nothing => {}
            Into::Local(_, name) => {
                self.bring(name, SlotKind::Local, &Ty::Timer);
            }
            Into::State(name) => {
                if let Some(Use::Slot(at)) = self.lookup(&name.text) {
                    self.gets(at, &Ty::optional(Ty::Timer));
                    self.changed(at);
                }
            }
        }
        self.statements(&timer.body, &UNKNOWN);
    }

    pub fn target_type(&self, name: &Name) -> Ty {
        let at = self.targets.get(&std::ptr::from_ref(name));
        at.map(|at| self.slots[*at].ty.clone()).unwrap_or_default()
    }

    fn change(&mut self, target: &'a Target, change: &'a Change) {
        let slot = match self.lookup(&target.name.text) {
            Some(Use::Slot(at)) => Some(at),
            _ => None,
        };
        if let Some(at) = slot {
            self.targets.insert(std::ptr::from_ref(&target.name), at);
        }
        let whole = slot.map(|at| self.slot_want(at)).unwrap_or_default();
        let mut ty = whole.clone();
        let mut is_key = false;
        if let Some(index) = &target.index {
            let at = self.expr(index, &UNKNOWN);
            is_key = matches!(at.plain(), Ty::Text | Ty::Written);
            ty = ty.element();
        }
        if let Some(field) = &target.field {
            ty = self.field(ty.plain(), &field.text);
        }
        let want = ty.clone();
        let given = match change {
            Change::Set(e) => self.expr(e, want.plain()),
            Change::By(BinaryOp::Add, e) => match self.expr(e, &want) {
                Ty::Int if ty.plain() == &Ty::Number => Ty::Number,
                other => other,
            },
            Change::By(_, e) => self.expr(e, &want),
            Change::Toggle => Ty::Bool,
            Change::Append(e) => Ty::list(self.expr(e, &want.element())),
            Change::Remove(e) => {
                self.expr(e, &Ty::Int);
                UNKNOWN
            }
            Change::Move(from, to) => {
                self.expr(from, &Ty::Int);
                self.expr(to, &Ty::Int);
                UNKNOWN
            }
        };
        let Some(slot) = slot else { return };
        let mut given = given;
        if let Some(field) = &target.field {
            given = match (whole.plain(), &target.index) {
                (Ty::Map(_), None) => Ty::map(given),
                _ => Ty::Shape(vec![Field { name: field.text.clone(), ty: given, is_always: true }]),
            };
        }
        if target.index.is_some() {
            given = if is_key { Ty::map(given) } else { Ty::list(given) };
        }
        if target.index.is_some() || target.field.is_some() {
            self.wants(slot, &given);
        } else {
            self.gets(slot, &given);
        }
        self.changed(slot);
    }

    fn read(&mut self, at: usize) {
        self.slots[at].is_used = true;
        if matches!(self.slots[at].kind, SlotKind::State(_)) {
            self.reach().reads.insert(at);
        }
    }

    pub(super) fn want(&mut self, e: &'a Expr, want: &Ty) {
        match &e.kind {
            ExprKind::Name(name) => {
                if let Some(Use::Slot(at)) = self.lookup(name) {
                    self.wants(at, want);
                }
            }
            ExprKind::Field { of, name, .. } => {
                if !matches!(self.ty(of).plain(), Ty::List(_) | Ty::Text | Ty::Map(_)) {
                    self.want(of, &Ty::shape(&name.text, want.clone()));
                }
            }
            ExprKind::Choose(_, a, b) | ExprKind::Binary(BinaryOp::Coalesce, a, b) => {
                self.want(a, want);
                self.want(b, want);
            }
            ExprKind::Call { path, arguments } if path.len() == 1 => {
                if let Some(of) = arguments.first().and_then(Argument::expr) {
                    self.want_through(&path[0].text, of, want);
                }
            }
            ExprKind::Method { of, name, .. } => self.want_through(&name.text, of, want),
            _ => {}
        }
    }

    fn want_through(&mut self, name: &str, of: &'a Expr, want: &Ty) {
        match super::plain_name(name) {
            "filter" | "sort" | "sortBy" | "slice" | "reverse" | "unique" | "filterEq" | "removeAt" => {
                self.want(of, want);
            }
            "first" | "last" | "find" => self.want(of, &Ty::list(want.plain().clone())),
            _ => {}
        }
    }

    pub(super) fn expr(&mut self, e: &'a Expr, want: &Ty) -> Ty {
        let ty = self.typed(e, want);
        self.find_spans(&ty, want);
        self.types.insert(std::ptr::from_ref(e), ty.clone());
        ty
    }

    fn find_spans(&mut self, ty: &Ty, want: &Ty) {
        match (ty.plain(), want.plain()) {
            (Ty::List(of), Ty::List(want)) => self.find_spans(of, want),
            (Ty::Declared(id), Ty::BuiltIn("Span")) => {
                self.spans.insert(*id);
            }
            _ => {}
        }
    }

    fn typed(&mut self, e: &'a Expr, want: &Ty) -> Ty {
        match &e.kind {
            ExprKind::Nil => Ty::Nil,
            ExprKind::Bool(_) => Ty::Bool,
            ExprKind::Infinity => Ty::Number,
            ExprKind::Number(_, is_whole) => {
                if *is_whole {
                    Ty::Int
                } else {
                    Ty::Number
                }
            }
            ExprKind::Percent(_) => Ty::Percent,
            ExprKind::Pixels(_) => Ty::Px,
            ExprKind::Text(text) if text.is_empty() && matches!(want.plain(), Ty::Image | Ty::Font | Ty::Color) => {
                Ty::Nil
            }
            ExprKind::Text(text) => written(text),
            ExprKind::Raw(_) => Ty::Text,
            ExprKind::Joined(pieces) => {
                for piece in pieces {
                    if let Piece::Value(e) = piece {
                        self.expr(e, &UNKNOWN);
                    }
                }
                Ty::Text
            }
            ExprKind::Name(name) => self.name(e, name, want),
            ExprKind::Binding(name) => {
                let Some(Use::Slot(at)) = self.lookup(&name.text) else { return UNKNOWN };
                self.wants(at, want);
                self.changed(at);
                self.slots[at].is_used = true;
                self.slots[at].ty.clone()
            }
            ExprKind::Case(_, None) => Ty::Written,
            ExprKind::Case(_, Some(arguments)) => {
                for argument in arguments {
                    if let Some(e) = argument.expr() {
                        self.expr(e, &UNKNOWN);
                    }
                }
                want.plain().clone()
            }
            ExprKind::List(items) => {
                let item = want.element();
                let all = items.iter().fold(UNKNOWN, |all, e| all.joined(&self.expr(e, &item)));
                Ty::list(all)
            }
            ExprKind::Record(entries) => self.record(entries, want),
            ExprKind::Unary(UnaryOp::Not, of) => {
                self.expr(of, &Ty::Bool);
                Ty::Bool
            }
            ExprKind::Unary(_, of) => self.numeric(of),
            ExprKind::Binary(op, a, b) => self.binary(*op, a, b, want),
            ExprKind::Choose(condition, a, b) => {
                self.expr(condition, &Ty::Bool);
                let held = self.scope.held.len();
                self.hold(condition);
                let first = self.expr(a, want);
                self.scope.held.truncate(held);
                let second = self.expr(b, want);
                first.joined(&second)
            }
            ExprKind::Field { of, name, .. } => self.member(e, of, &name.text, want),
            ExprKind::Index(of, at) => {
                let key = self.expr(at, &UNKNOWN);
                let wanted = match key.plain() {
                    Ty::Int | Ty::Number => Ty::list(want.plain().clone()),
                    Ty::Text | Ty::Written if !matches!(self.ty(of).plain(), Ty::Shape(_)) => {
                        Ty::map(want.plain().clone())
                    }
                    Ty::Text => Ty::map(want.plain().clone()),
                    _ => UNKNOWN,
                };
                match self.expr(of, &wanted).plain() {
                    Ty::Map(item) => Ty::optional((**item).clone()),
                    ty @ Ty::Shape(_) => Ty::optional(ty.element()),
                    ty => ty.element(),
                }
            }
            ExprKind::Call { path, arguments } => self.call(e, path, arguments, want),
            ExprKind::Method { of, name, arguments } => self.method(e, of, name, arguments, want),
            ExprKind::Lambda(names, body) => {
                self.lambda(names, body, &[], &UNKNOWN);
                Ty::Function
            }
            ExprKind::Await { timeout, call } => {
                if let Some(timeout) = timeout {
                    self.expr(timeout, &Ty::Number);
                }
                self.expr(call, want)
            }
        }
    }

    fn name(&mut self, e: &'a Expr, name: &str, want: &Ty) -> Ty {
        let Some(found) = self.lookup(name) else {
            let file = self.scope.file;
            if self.project().function(file, name).is_some() {
                self.reach().calls.insert(Owner::Function(file, name.into()));
                return Ty::Function;
            }
            return UNKNOWN;
        };
        self.uses.insert(std::ptr::from_ref(e), found.clone());
        match found {
            Use::Slot(at) => {
                self.read(at);
                self.wants(at, want);
                self.see_slot(at, want);
                let ty = self.slots[at].ty.clone();
                self.plain_if_held(e, name, ty)
            }
            Use::Event("slot", key) => self.fill_types.get(&(name.into(), key)).cloned().unwrap_or_default(),
            Use::Event("onChange", _) => self.scope.control.clone(),
            Use::Event(event, name) => wants::event(event)
                .iter()
                .find(|(known, _)| *known == name)
                .map(|(_, ty)| ty.clone())
                .unwrap_or_default(),
            Use::Type(_) | Use::File(_) => UNKNOWN,
        }
    }

    fn plain_if_held(&mut self, e: &'a Expr, path: &str, ty: Ty) -> Ty {
        if ty.is_optional() && self.scope.held.iter().any(|held| held == path) {
            self.held.insert(std::ptr::from_ref(e));
            return ty.plain().clone();
        }
        ty
    }

    fn member(&mut self, e: &'a Expr, of: &'a Expr, name: &str, want: &Ty) -> Ty {
        if let ExprKind::Name(base) = &of.kind {
            if base == "env" && name == "rtl" {
                return Ty::Bool;
            }
            match self.lookup(base) {
                Some(Use::Type(id)) => {
                    self.uses.insert(std::ptr::from_ref(of), Use::Type(id));
                    return Ty::Declared(id);
                }
                Some(Use::File(file)) => {
                    self.uses.insert(std::ptr::from_ref(of), Use::File(file));
                    let Some((at, state)) = self.project().state(file, name) else { return UNKNOWN };
                    let slot = self.state_slot(at, state);
                    return self.slots[slot].ty.clone();
                }
                _ => {}
            }
        }
        if let ExprKind::Field { of: base, name: ty, .. } = &of.kind
            && let ExprKind::Name(alias) = &base.kind
            && let Some(Use::File(file)) = self.lookup(alias)
            && let Some(id) = self.type_id(file, &ty.text)
        {
            self.uses.insert(std::ptr::from_ref(of), Use::Type(id));
            return Ty::Declared(id);
        }
        let wanted = match self.ty(of).plain() {
            Ty::List(_) | Ty::Text | Ty::Written | Ty::Map(_) => UNKNOWN,
            Ty::Unknown | Ty::Nil if matches!(name, "count" | "isEmpty") => UNKNOWN,
            _ => Ty::shape(name, want.clone()),
        };
        let is_by_blank = std::mem::take(&mut self.is_by_blank);
        let base = self.expr(of, &wanted);
        let ty = self.field(&base, name);
        self.is_by_blank = is_by_blank;
        self.see_field(&base, name, &ty, want);
        self.is_by_blank = false;
        match path(e) {
            Some(path) => self.plain_if_held(e, &path, ty),
            None => ty,
        }
    }

    fn record(&mut self, entries: &'a [Entry], want: &Ty) -> Ty {
        let mut fields = Vec::new();
        let mut spread = UNKNOWN;
        for entry in entries {
            match entry {
                Entry::Spread(e) => {
                    let ty = self.expr(e, want);
                    spread = spread.joined(ty.plain());
                }
                Entry::Field { name, value } => {
                    let known = match want.plain() {
                        Ty::Map(of) => (**of).clone(),
                        ty => self.field(ty, &name.text),
                    };
                    let ty = self.expr(value, known.plain());
                    if let (Ty::Declared(id), true) = (want.plain(), ty.may_be_nil()) {
                        let twin = self.twins.get(*id).copied().unwrap_or(*id);
                        self.gets_nil.insert((twin, name.text.clone()));
                    }
                    fields.push(Field { name: name.text.clone(), ty, is_always: true });
                }
            }
        }
        match (spread, want.plain()) {
            (UNKNOWN, Ty::Map(_)) => Ty::map(fields.iter().fold(UNKNOWN, |all, field| all.joined(&field.ty))),
            (UNKNOWN, ty @ (Ty::Declared(_) | Ty::BuiltIn(_))) => ty.clone(),
            (UNKNOWN, _) => Ty::Shape(fields),
            (Ty::Shape(known), _) => Ty::Shape(known).refined(&Ty::Shape(fields)),
            (ty, _) => ty,
        }
    }

    pub(super) fn numeric(&mut self, e: &'a Expr) -> Ty {
        self.expr(e, &Ty::Numeric)
    }

    fn binary(&mut self, op: BinaryOp, a: &'a Expr, b: &'a Expr, want: &Ty) -> Ty {
        use BinaryOp::{Add, And, Coalesce, Div, Eq, Ge, Gt, Le, Lt, Mod, Mul, Ne, Or, Sub};
        match op {
            And | Or => {
                let first = self.expr(a, want);
                let held = self.scope.held.len();
                if op == And {
                    self.hold(a);
                }
                let second = self.expr(b, want);
                self.scope.held.truncate(held);
                match (&first, &second) {
                    _ if *want == Ty::Bool => Ty::Bool,
                    (Ty::Bool, Ty::Bool) => Ty::Bool,
                    _ => first.plain().joined(&second),
                }
            }
            Coalesce => {
                let first = self.expr(a, &Ty::Optional(Box::new(want.clone())));
                let second = self.expr(b, want);
                if matches!(self.ty(a), Ty::Unknown | Ty::Nil) {
                    self.want(a, &Ty::Optional(Box::new(second.plain().clone())));
                }
                first.plain().joined(&second)
            }
            Eq | Ne => {
                let (left, right) = (self.ty(a), self.ty(b));
                let wanted = |other: &Expr, ty: &Ty| match (&other.kind, ty) {
                    (ExprKind::Nil, _) => Ty::Optional(Box::new(UNKNOWN)),
                    (ExprKind::Text(text), _) if text.is_empty() => UNKNOWN,
                    (_, Ty::Written) => Ty::Text,
                    (_, ty) => ty.plain().clone(),
                };
                let (for_a, for_b) = (wanted(b, &right), wanted(a, &left));
                self.is_by_blank = b.text() == Some("");
                self.expr(a, &for_a);
                self.is_by_blank = a.text() == Some("");
                self.expr(b, &for_b);
                self.is_by_blank = false;
                Ty::Bool
            }
            Lt | Le | Gt | Ge => {
                self.numeric(a);
                self.numeric(b);
                Ty::Bool
            }
            Add => {
                let first = self.expr(a, &UNKNOWN);
                let second = self.expr(b, &UNKNOWN);
                for (one, other, e) in [(&first, &second, a), (&second, &first, b)] {
                    if *one == UNKNOWN && other.plain().is_numeric() {
                        self.want(e, &Ty::Numeric);
                    }
                }
                match (first.plain(), second.plain()) {
                    (Ty::Text | Ty::Written, _) | (_, Ty::Text | Ty::Written) => Ty::Text,
                    (Ty::Unknown, Ty::Unknown) => UNKNOWN,
                    (a, b) => a.joined(b),
                }
            }
            Div => {
                self.numeric(a);
                self.numeric(b);
                Ty::Number
            }
            Sub | Mul | Mod => {
                let first = self.numeric(a);
                let second = self.numeric(b);
                first.plain().joined(second.plain())
            }
        }
    }

    pub(super) fn lambda(&mut self, names: &'a [Name], body: &'a Expr, given: &[Ty], want: &Ty) -> Ty {
        let depth = self.scope.names.len();
        for (i, name) in names.iter().enumerate() {
            let ty = given.get(i).cloned().unwrap_or_default();
            self.bring(name, SlotKind::Lambda, &ty);
        }
        let ty = self.expr(body, want);
        self.scope.names.truncate(depth);
        ty
    }

    pub(super) fn wants_of(&self, name: &Name) -> Ty {
        self.slot_at(name).map(|at| self.slots[at].wants.clone()).unwrap_or_default()
    }
}

fn written(text: &str) -> Ty {
    let is_name = text.chars().all(|c| c.is_alphanumeric() || c == '_');
    if is_name || text.starts_with('#') || text.contains(['|', '@']) { Ty::Written } else { Ty::Text }
}

pub fn argument_name(e: &Expr, position: usize) -> String {
    let name = match &e.kind {
        ExprKind::Name(name) => name.clone(),
        ExprKind::Field { name, .. } => name.text.clone(),
        _ => String::new(),
    };
    match (name.is_empty() || matches!(name.as_str(), "count" | "first" | "last" | "isEmpty"), position) {
        (false, _) => name,
        (true, 0) => "value".into(),
        (true, i) => format!("value{}", i + 1),
    }
}

fn event_key(event: &str) -> &'static str {
    const KNOWN: &[&str] = &[
        "onLink",
        "onDrag",
        "onReveal",
        "reveal",
        "onAccessibilityAction",
        "accessibilityAction",
        "onSwipe",
        "onHover",
        "onFocus",
        "onDoubleTap",
        "onPress",
        "onMagnify",
        "onRotate",
        "onScroll",
        "onLook",
        "onMove",
        "onScrub",
        "onPage",
        "onZoom",
        "onRemove",
        "onChange",
        "onTap",
        "onMenu",
        "onLongPress",
    ];
    KNOWN.iter().find(|known| **known == event).copied().unwrap_or("")
}

fn type_key(ty: &Ty) -> String {
    format!("{ty:?}")
}

impl Word {
    pub fn is_changeable(self) -> bool {
        self != Word::Let
    }
}
