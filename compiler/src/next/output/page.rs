use std::collections::{HashMap, HashSet};
use std::mem;
use std::rc::Rc;

use loom_page::{
    ActionOp, BinaryOp, Change, Document, Expr as Code, Extra, FirstValue, Handler, Instr, Node, NodeKind, Prop,
    PropKey, PropValue, Record, Source, StateSlot, Value, limits,
};

use super::actions::{Before, reads};
use super::checked::{self, Called, Component, Expr, ExprKind, FunctionBody, Let, LocalId, Page, Shape, Type};
use super::expressions::shortened;
use super::faults::Faults;
use super::functions::{Found, Kinds};
use super::measure::{Counts, each_part, uses};
use super::scope::{Bound, Part, Scope};
use super::{
    DEEPEST_VIEW, MOST_APP_FUNCTIONS, MOST_CHANGES, MOST_HANDLERS, MOST_LOCALS, MOST_PARAMETERS, MOST_SOURCES,
    MOST_STATES, Result, Writer, later, too_long,
};
use crate::next::files::Files;
use crate::next::mistake::Mistake;
use crate::next::place::Place;

const DEEPEST: usize = 32;
pub(super) const LONGEST_CHAIN: usize = 32;

impl<'a> Writer<'a> {
    pub(super) fn new(page: &'a Page, files: &Files) -> Writer<'a> {
        Writer {
            page,
            opened: page.opened,
            bodies: HashMap::new(),
            bodies_alone: HashMap::new(),
            needed: Vec::new(),
            first: Vec::new(),
            components: Vec::new(),
            body_places: Vec::new(),
            is_in_body: false,
            inside_bodies: HashSet::new(),
            functions_inside: Vec::new(),
            counts: Counts::of(page),
            kinds: Kinds::of(page),
            exprs: Vec::new(),
            known_exprs: HashMap::new(),
            faults: Faults::new(files),
            is_deep: false,
            constants: vec![None; page.constants.len()],
            lets: HashMap::new(),
            known_functions: HashMap::new(),
            open_functions: Vec::new(),
            page_s_names: Scope::empty(),
            depth: 0,
            visited: 0,
            levels: 0,
            deepest: (0, Place::default()),
            using: None,
            nested: 0,
            emitted: 0,
            reads_environment: false,
            listed: Vec::new(),
            lists: Vec::new(),
            known_rows: HashMap::new(),
            written: 0,
            at: Place::default(),
            known_closed: HashMap::new(),
            lengths: vec![0; page.locals.len()],
            shown_states: {
                let opened = page.component(page.opened);
                (opened.parameters.len() + opened.states.len()) as i32
            },
            hidden: Vec::new(),
            declared: Default::default(),
            sources: Vec::new(),
            structural: None,
            takes_tab: false,
            fields_keep_return: false,
            within: 0,
            branches: Vec::new(),
            is_upright: true,
            asks_direction: false,
            scrolls: None,
            scroll_around: None,
            in_milliseconds: Vec::new(),
            the_engine_writes: Vec::new(),
            rows: None,
            keys: Vec::new(),
            loads: Vec::new(),
            uses: 0,
            timers: Vec::new(),
            actions: Vec::new(),
            known_actions: HashMap::new(),
            waiting: Vec::new(),
            heard: Vec::new(),
            handlers: Vec::new(),
            nodes: Vec::new(),
            functions: Vec::new(),
            extra: Extra { own_names: true, sleeps_give_nothing: true, ..Extra::default() },
        }
    }

    pub(super) fn document(mut self) -> Result<Document> {
        let page = self.page;
        let opened = page.component(page.opened);
        for (n, constant) in page.constants.iter().enumerate() {
            if !matches!(constant.value.ty, Type::Function(..)) {
                self.constants[n] = self.constant(&constant.value, &Scope::empty())?;
            }
        }
        let (mut state, scope) = self.states(opened)?;
        self.page_s_names = self.function_names(opened, scope.clone());
        self.follow_all();
        self.state_sources(opened, &self.page_s_names.clone())?;
        self.public_functions()?;
        self.changes(opened)?;
        let roots = self.component_views(opened, scope)?;
        let root = match roots[..] {
            [root] if !self.is_open(root) => root,
            _ => {
                self.mark_alone(&roots);
                self.stack(roots)
            }
        };
        self.has_room_for_views()?;
        self.is_shallow()?;
        self.bodies_fit_in_rows(root)?;
        self.key_handlers(root)?;
        self.load_handler()?;
        state.append(&mut self.hidden);
        self.match_the_engine_s_kinds(&mut state);
        if state.len() > MOST_STATES || self.functions.len() > MOST_APP_FUNCTIONS {
            return Err(too_long(opened.place));
        }
        self.names_fit()?;
        let animation = self.structural.map(|seconds| ("structuralAnimation".into(), Value::Double(seconds)));
        let tab = self.takes_tab.then(|| ("takesTab".into(), Value::Bool(true)));
        let fields_first = self.fields_keep_return.then(|| ("fieldsKeepReturn".into(), Value::Bool(true)));
        let functions = self.known_functions.values().chain(&self.functions_inside).copied().collect();
        self.extra.needed = mem::take(&mut self.needed).into();
        self.extra.first = mem::take(&mut self.first).into();
        self.extra.components = mem::take(&mut self.components).into();
        self.extra.places = self.faults.places(&functions, &mut self.actions);
        Code::link(&mut self.exprs);
        Ok(Document {
            title: opened.name.as_str().into(),
            state,
            exprs: self.exprs,
            actions: self.actions,
            nodes: self.nodes,
            root,
            functions: self.functions,
            handlers: self.handlers,
            sources: self.sources.into(),
            meta: Record::from_pairs(animation.into_iter().chain(tab).chain(fields_first).chain(self.declared.told())),
            extra: Some(Box::new(self.extra)),
        })
    }

    fn names_fit(&self) -> Result<()> {
        for external in &self.page.externs {
            let name = external.app_name();
            if name.len() > limits::NAME_BYTES && self.functions.iter().any(|function| **function == *name) {
                return Err(too_long_a_name(external.place, &external.name, "with the path of its file, its name"));
            }
        }
        let handlers = self.page.functions.iter().filter(|f| f.is_public && f.of == Some(self.page.opened));
        handlers
            .filter(|function| function.name.len() > limits::NAME_BYTES)
            .try_for_each(|function| Err(too_long_a_name(function.place, &function.name, "its name")))
    }

    fn match_the_engine_s_kinds(&mut self, state: &mut [StateSlot]) {
        for &slot in &self.the_engine_writes {
            let first = &mut state[slot as usize].initial;
            *first = shortened(first.clone());
        }
        let mut actions = mem::take(&mut self.actions);
        for (index, action) in (0..).zip(&mut actions) {
            if !self.inside_bodies.contains(&index) {
                self.match_kinds_in(&mut action.ops);
            }
        }
        self.actions = actions;
    }

    fn match_kinds_in(&mut self, ops: &mut [ActionOp]) {
        for op in ops {
            match op {
                ActionOp::Set { slot, expr } if self.the_engine_writes.contains(slot) => {
                    if let [Instr::Push(value)] = &self.exprs[*expr as usize].code[..] {
                        let value = shortened(value.clone());
                        *expr = self.intern(vec![Instr::Push(value)]);
                    }
                }
                ActionOp::Animate { ops, .. } | ActionOp::Timer { ops, .. } => self.match_kinds_in(ops),
                ActionOp::IfElse { then, otherwise, .. } => {
                    self.match_kinds_in(then);
                    self.match_kinds_in(otherwise);
                }
                _ => {}
            }
        }
    }

    fn is_shallow(&self) -> Result<()> {
        let mut levels = vec![1; self.nodes.len()];
        for (n, node) in self.nodes.iter().enumerate() {
            let below = node.children.iter().map(|&child| levels[child as usize]).max();
            let body = node.component().map(|component| levels[self.components[component].root as usize]);
            levels[n] = body.unwrap_or(below.unwrap_or(0) + 1);
        }
        if levels.into_iter().max().unwrap_or(0) > DEEPEST_VIEW { Err(too_long(self.deepest.1)) } else { Ok(()) }
    }

    pub(super) fn mark_alone(&mut self, views: &[i32]) {
        let &[view] = views else { return };
        let node = &mut self.nodes[view as usize];
        match node.kind {
            NodeKind::ForEach => {}
            NodeKind::Component => self.mark_body_alone(view),
            NodeKind::Conditional => {
                node.children.to_vec().iter().for_each(|&branch| self.mark_alone(&[branch]));
            }
            kind if kind.is_transparent() => {
                let inside = node.children.to_vec();
                self.mark_alone(&inside);
            }
            _ => node.props.push(Prop::new(PropKey::Alone, PropValue::Constant(Value::Bool(true)))),
        }
    }

    pub(super) fn stack(&mut self, children: Vec<i32>) -> i32 {
        let props = self.stack_s_props();
        self.add(Node::new(NodeKind::Vstack, props, children))
    }

    pub(super) fn deeper(&mut self, place: Place) -> Result<()> {
        if self.depth == DEEPEST {
            return Err(too_long(place));
        }
        self.depth += 1;
        Ok(())
    }

    pub(super) fn add(&mut self, mut node: Node) -> i32 {
        if matches!(node.kind, NodeKind::Vstack | NodeKind::Hstack) && node.prop(PropKey::Justify).is_none() {
            node.props.push(Prop::new(PropKey::Justify, PropValue::Constant(Value::string("start"))));
        }
        self.nodes.push(node);
        self.nodes.len() as i32 - 1
    }

    pub(super) fn add_handler(&mut self, name: &str, parameters: usize, action: i32) -> Result<()> {
        if parameters > MOST_PARAMETERS || self.handlers.len() == MOST_HANDLERS {
            return Err(too_long(self.at));
        }
        self.handlers.push(Handler { name: name.into(), parameters, action });
        Ok(())
    }

    pub(super) fn add_source(&mut self, source: Source, place: Place) -> Result<()> {
        if source.args.len() > MOST_PARAMETERS || self.sources.len() == MOST_SOURCES {
            return Err(too_long(place));
        }
        self.sources.push(source);
        Ok(())
    }

    pub(super) fn app_function(&mut self, name: &str) -> i32 {
        if let Some(known) = self.functions.iter().position(|function| &**function == name) {
            return known as i32;
        }
        self.functions.push(name.into());
        self.functions.len() as i32 - 1
    }

    fn states(&mut self, opened: &'a Component) -> Result<(Vec<StateSlot>, Scope<'a>)> {
        let mut scope = Scope::empty();
        let mut slots = Vec::with_capacity(opened.parameters.len() + opened.states.len());
        let parameters = opened.parameters.iter().map(|parameter| (parameter.local, parameter.default.as_ref(), None));
        let states = opened.states.iter().map(|state| (state.local, Some(&state.first), state.source.as_ref()));
        let states: Vec<_> = parameters.chain(states).collect();
        for (slot, (local, _, source)) in (0..).zip(&states) {
            scope.bind(*local, Bound::State(slot));
            if source.and_then(time_s) == Some("time.frame") {
                self.in_milliseconds.push(slot);
                self.the_engine_writes.push(slot);
            }
        }
        scope.is_component_s();
        let names = self.function_names(opened, scope.clone());
        for (slot, (local, first, _)) in (0..).zip(&states) {
            let named = self.page.local(*local);
            let initial = self.first_value(slot, *first, &named.ty, &names)?;
            slots.push(StateSlot { name: named.name.as_str().into(), initial });
        }
        Ok((slots, scope))
    }

    fn first_value(&mut self, slot: i32, first: Option<&'a Expr>, ty: &Type, scope: &Scope<'a>) -> Result<Value> {
        let Some(first) = first else {
            self.needed.push(slot);
            return Ok(self.empty(ty));
        };
        self.reads_environment = false;
        let mut code = self.code(first, scope)?;
        if self.reads_environment {
            let mistake = later(first.place, "`env.reducedMotion` in a first value");
            return Err(Box::new(mistake.help("Read it where you use it")));
        }
        if self.in_milliseconds.contains(&slot) {
            code.extend([Instr::Push(Value::Int(1000)), Instr::Binary(BinaryOp::Mul)]);
        }
        if let Some(known) = self.folded(&code) {
            return Ok(known);
        }
        let expr = self.kept(code);
        self.first.push(FirstValue { slot, expr });
        Ok(self.empty(ty))
    }

    fn changes(&mut self, opened: &'a Component) -> Result<()> {
        for handler in &opened.handlers {
            let checked::Hears::Source(local) = handler.hears;
            let slot = match self.page_s_names.bound(local) {
                Some(Bound::State(slot)) => slot,
                _ => return Err(later(handler.place, "on change")),
            };
            let Some(source) = self.sources.iter().position(|source| source.slot == slot) else {
                return Err(later(handler.place, "on change"));
            };
            if self.extra.changes.len() == MOST_CHANGES {
                return Err(too_long(handler.place));
            }
            let mut names = self.page_s_names.clone();
            for name in &handler.action.names {
                let index = names.push(*name);
                if self.in_milliseconds.contains(&slot) {
                    names.bind(*name, Bound::Event(Part::Code(super::expressions::seconds(Instr::Local(index)))));
                }
            }
            let action = self.named_action(names, &handler.action.body, handler.action.overlap)?;
            let takes_values = !handler.action.names.is_empty();
            self.extra.changes.push(Change { source: source as i32, action, takes_values });
        }
        Ok(())
    }

    fn empty(&self, ty: &Type) -> Value {
        match ty {
            Type::String => Value::string(""),
            Type::Bool => Value::Bool(false),
            Type::Int
            | Type::Number
            | Type::Px
            | Type::Percent
            | Type::Length
            | Type::Extent
            | Type::PxPart
            | Type::Date => Value::Int(0),
            Type::List(_) => Value::list(Vec::new()),
            Type::Dictionary(_) => Value::Record(Record::empty()),
            Type::Declared(id) => match &self.page.declared(*id).shape {
                Shape::Record(fields) => {
                    let fields = fields.iter().map(|field| (Rc::from(field.name.as_str()), self.empty(&field.ty)));
                    Value::Record(Record::from_pairs(fields))
                }
                Shape::Enum(cases) => match cases.iter().find(|case| case.holds.is_none()) {
                    Some(case) => Value::string(&case.name),
                    None => Value::Null,
                },
            },
            _ => Value::Null,
        }
    }

    pub(super) fn function_names(&self, component: &'a Component, mut scope: Scope<'a>) -> Scope<'a> {
        for one in &component.lets {
            let given = Bound::Given(&one.value, scope.clone());
            scope.bind_everywhere(one.local, given);
        }
        scope
    }

    fn state_sources(&mut self, opened: &'a Component, scope: &Scope<'a>) -> Result<()> {
        for state in &opened.states {
            let Some(Bound::State(slot)) = scope.bound(state.local) else { continue };
            let Some(source) = &state.source else { continue };
            let made = self.source(slot, source, scope)?;
            self.add_source(made, source.place)?;
        }
        Ok(())
    }

    fn public_functions(&mut self) -> Result<()> {
        for function in &self.page.functions {
            let FunctionBody::Actions(body) = &function.body else { continue };
            if !function.is_public || function.of != Some(self.page.opened) {
                continue;
            }
            let mut names = self.page_s_names.clone();
            for parameter in &function.parameters {
                names.push(parameter.local);
            }
            let action = self.named_action(names, body, checked::Overlap::Together)?;
            self.at = function.place;
            self.add_handler(&function.name, function.parameters.len(), action)?;
        }
        Ok(())
    }

    fn named_action(
        &mut self,
        mut scope: Scope<'a>,
        body: &'a [checked::Statement],
        overlap: checked::Overlap,
    ) -> Result<i32> {
        let found = Found::in_body(body);
        let mut before = Before::default();
        let often = self.read_often(|this, local| reads(body, local) + this.kinds.calls_that_read(&found, local));
        self.keep_often(&often, &mut scope, |this, one, scope| {
            if scope.count >= MOST_LOCALS {
                return Err(too_long(one.value.place));
            }
            before.names.push(this.expression(&one.value, scope)?);
            scope.bind_late(one.local, Bound::Local(scope.count));
            scope.count += 1;
            Ok(())
        })?;
        self.body_after(before, body, overlap, scope)
    }

    pub(super) fn read_often(&self, count: impl Fn(&Self, LocalId) -> usize) -> Vec<LocalId> {
        let lets = &self.page.component(self.opened).lets;
        let mut counts: Vec<usize> = lets.iter().map(|one| count(self, one.local)).collect();
        let mut is_kept = vec![false; lets.len()];
        for (at, one) in lets.iter().enumerate().rev().filter(|(_, one)| !self.is_function(one.local)) {
            is_kept[at] = counts[at] > 1 && !self.is_plain(&one.value, &self.page_s_names);
            let times = if is_kept[at] { 1 } else { counts[at] };
            let found = Found::in_value(&one.value);
            for (earlier, count) in lets[..at].iter().zip(&mut counts).filter(|_| times > 0) {
                let uses = uses(&one.value, earlier.local) + self.kinds.calls_that_read(&found, earlier.local);
                *count = count.saturating_add(uses.saturating_mul(times));
            }
        }
        let mut lengths = vec![0; lets.len()];
        for (at, one) in lets.iter().enumerate().filter(|(at, _)| counts[*at] > 0) {
            let read = lets[..at].iter().zip(&lengths).filter(|(earlier, _)| uses(&one.value, earlier.local) > 0);
            let length = 1 + read.map(|(_, length)| *length).max().unwrap_or(0);
            is_kept[at] |= length == LONGEST_CHAIN;
            lengths[at] = if is_kept[at] { 0 } else { length };
        }
        lets.iter().zip(is_kept).filter_map(|(one, is_kept)| is_kept.then_some(one.local)).collect()
    }

    pub(super) fn keep_often(
        &mut self,
        often: &[LocalId],
        scope: &mut Scope<'a>,
        mut keep: impl FnMut(&mut Self, &'a Let, &mut Scope<'a>) -> Result<()>,
    ) -> Result<()> {
        let lets = if often.is_empty() { &[] } else { &self.page.component(self.opened).lets[..] };
        for one in lets {
            if often.contains(&one.local) {
                keep(self, one, scope)?;
            } else {
                let given = Bound::Given(&one.value, scope.clone());
                scope.bind_everywhere(one.local, given);
            }
        }
        Ok(())
    }

    fn length(&self, value: &Expr) -> usize {
        let mut length = match value.kind {
            ExprKind::Local(local) => self.lengths[local.0 as usize],
            _ => 0,
        };
        each_part(value, &mut |part| length = length.max(self.length(part)));
        length
    }

    pub(super) fn is_function(&self, local: LocalId) -> bool {
        matches!(self.page.local(local).ty, Type::Function(..))
    }

    pub(super) fn followed(
        &mut self,
        local: LocalId,
        value: &'a Expr,
        slot: i32,
        scope: &mut Scope<'a>,
    ) -> Result<Option<i32>> {
        let from = scope.clone();
        let length = self.length(value) + 1;
        let is_short = self.is_plain(value, &from) || self.counts.most(local) <= 1;
        if self.is_function(local) || is_short && length < LONGEST_CHAIN {
            self.lengths[local.0 as usize] = length;
            scope.bind(local, Bound::Given(value, from));
            return Ok(None);
        }
        let code = self.code(value, &from)?;
        if let Some(value) = self.folded(&code) {
            scope.bind(local, Bound::Fixed(value));
            return Ok(None);
        }
        let expr = self.intern(code);
        scope.bind(local, Bound::Follows(slot, value, from));
        Ok(Some(expr))
    }

    pub(super) fn name_value(
        &mut self,
        local: LocalId,
        value: &'a Expr,
        from: &Scope<'a>,
        scope: &mut Scope<'a>,
        held: &mut super::views::Held,
    ) -> Result<()> {
        self.name_value_if(&[], local, value, from, scope, held)
    }

    pub(super) fn name_value_if(
        &mut self,
        guard: &[Vec<Instr>],
        local: LocalId,
        value: &'a Expr,
        from: &Scope<'a>,
        scope: &mut Scope<'a>,
        held: &mut super::views::Held,
    ) -> Result<()> {
        let length = self.length(value) + 1;
        let is_short = self.is_plain(value, from) || self.counts.most(local) <= 1;
        if self.is_function(local) || is_short && length < LONGEST_CHAIN {
            self.lengths[local.0 as usize] = length;
            scope.bind(local, Bound::Given(value, from.clone()));
            return Ok(());
        }
        let code = self.code(value, &from.at(scope.count))?;
        if let Some(value) = self.folded(&code) {
            scope.bind(local, Bound::Fixed(value));
            return Ok(());
        }
        let code = self.guarded(&mut guard.to_vec(), code, Value::Null)?;
        held.hold(self.intern(code), value.place)?;
        scope.bind(local, Bound::Held(scope.count, value, from.clone()));
        scope.count += 1;
        Ok(())
    }
}

pub(super) fn app_name(external: &checked::Extern) -> String {
    external.app_name()
}

fn too_long_a_name(place: Place, name: &str, what: &str) -> Box<Mistake> {
    let most = limits::NAME_BYTES;
    Box::new(Mistake::error(place, format!("`{name}` can't be compiled: {what} has more than {most} bytes")))
}

fn time_s(call: &Expr) -> Option<&'static str> {
    match &call.kind {
        ExprKind::Call { what: Called::BuiltIn { name, .. }, .. } if name.starts_with("time.") => Some(name),
        _ => None,
    }
}
