use std::collections::HashMap;
use std::mem;

use loom_page::{
    Action, ActionOp, Component as Body, ComponentValue, FirstOf, Instr, Node, NodeKind, Overlap, Prop, PropKey,
    PropValue, Value,
};

use super::actions;
use super::checked::{self, Component, ComponentId, Expr, FunctionId, LocalId, Use, View};
use super::events::{Branch, KeyTaken, Loads, Rows};
use super::scope::{Bound, Inside, Scope};
use super::views::Layer;
use super::waits::Waiting;
use super::{MOST_PROPERTIES, Result, ScrollAround, Writer, later, too_long};
use crate::next::place::Place;

impl<'a> Writer<'a> {
    pub(super) fn instance(&mut self, used: &'a Use, scope: &Scope<'a>, layers: &[Layer<'a>]) -> Result<Vec<i32>> {
        let component = self.page.component(used.component);
        if !used.modifiers.is_empty() || !layers.is_empty() {
            return Err(later(used.place, "A modifier on a component with a state"));
        }
        let has_slots = component.slots.iter().any(|slot| !slot.name.is_empty());
        if has_slots || !used.content.is_empty() || used.slots.iter().any(Option::is_some) {
            return Err(later(used.place, "A block of a component with a state"));
        }
        if let Some(heard) = used.heard.first() {
            return Err(later(heard.place, "A block for an event of a component with a state"));
        }
        if component.parameters.len() >= MOST_PROPERTIES {
            return Err(too_long(used.place));
        }
        let number = self.body(used.component)?;
        let root = &self.nodes[self.components[number as usize].root as usize];
        if root.kind == NodeKind::Group && root.children.is_empty() {
            return Ok(Vec::new());
        }
        let mut props = vec![Prop::new(PropKey::Value, PropValue::Constant(Value::Int(i64::from(number))))];
        self.uses += 1;
        let mut inside = Scope::within(Inside { number: self.uses, used, user: scope.clone() }, scope.count);
        for (parameter, given) in component.parameters.iter().zip(&used.given) {
            let (value, from): (&'a Expr, _) = match (given, &parameter.default) {
                (Some(checked::Value::Binding(_)), _) => {
                    return Err(later(used.place, "A `$` for a component with a state"));
                }
                (Some(checked::Value::Expr(value)), _) => (value, scope.clone()),
                (None, Some(default)) => (default, inside.clone()),
                (None, None) => return Err(later(used.place, "A missing parameter")),
            };
            if self.is_function(parameter.local) {
                return Err(later(used.place, "A function for a component with a state"));
            }
            let code = self.code(value, &from)?;
            props.push(Prop::new(PropKey::Items, PropValue::Expr(self.kept(code))));
            inside.bind(parameter.local, Bound::Given(value, from));
        }
        Ok(vec![self.add(Node::new(NodeKind::Component, props, Vec::new()))])
    }

    fn body(&mut self, id: ComponentId) -> Result<i32> {
        if let Some(&(known, asks)) = self.bodies.get(&(id, self.is_upright)) {
            self.asks_direction |= asks;
            return Ok(known);
        }
        let component = self.page.component(id);
        self.deeper(component.place)?;
        let known = (self.actions.len(), self.nodes.len(), self.handlers.len());
        let mut apart = Apart::of(id, component.place, self.is_upright);
        apart.swap(self);
        let body = self.written_body(component);
        apart.swap(self);
        self.depth -= 1;
        let body = body?;
        self.stands_alone(&apart, known, component.place)?;
        self.functions_inside.extend(apart.known_functions.into_values());
        let number = self.add_body(body, component.place);
        let asks = apart.asks_direction;
        self.asks_direction |= asks;
        for is_upright in [true, false] {
            if !asks || is_upright == self.is_upright {
                self.bodies.insert((id, is_upright), (number, asks));
            }
        }
        Ok(number)
    }

    fn add_body(&mut self, body: Body, place: Place) -> i32 {
        self.components.push(body);
        self.body_places.push(place);
        self.components.len() as i32 - 1
    }

    pub(super) fn is_open(&self, node: i32) -> bool {
        let node = &self.nodes[node as usize];
        match node.component() {
            Some(component) => self.is_open(self.components[component].root),
            None => node.kind.is_transparent(),
        }
    }

    pub(super) fn mark_body_alone(&mut self, used: i32) {
        let Some(component) = self.nodes[used as usize].component() else { return };
        let number = match self.bodies_alone.get(&component) {
            Some(&known) => known,
            None => {
                let mut body = self.components[component].clone();
                body.root = self.copied(body.root);
                self.mark_alone(&[body.root]);
                let number = self.add_body(body, self.body_places[component]);
                self.bodies_alone.insert(component, number);
                number
            }
        };
        let value = PropValue::Constant(Value::Int(i64::from(number)));
        self.nodes[used as usize].props[0] = Prop::new(PropKey::Value, value);
    }

    fn copied(&mut self, node: i32) -> i32 {
        let mut copy = self.nodes[node as usize].clone();
        copy.children.iter_mut().for_each(|child| *child = self.copied(*child));
        self.nodes.push(copy);
        self.nodes.len() as i32 - 1
    }

    pub(super) fn bodies_fit_in_rows(&self, root: i32) -> Result<()> {
        let components = &self.components;
        let mut are_in_rows = vec![false; components.len()];
        self.each_view(root, false, &mut |node, is_in_row| {
            node.component().into_iter().for_each(|used| are_in_rows[used] |= is_in_row);
        });
        for (n, component) in components.iter().enumerate().rev() {
            let is_in_row = are_in_rows[n];
            let mut found = None;
            self.each_view(component.root, is_in_row, &mut |node, is_in_row| {
                node.component().into_iter().for_each(|used| are_in_rows[used] |= is_in_row);
                found = found.or_else(|| is_later_in_a_row(node));
            });
            if is_in_row && self.is_open(component.root) {
                found = found.or(Some("A component with a state and more than one view in a row"));
            }
            if is_in_row && can_head(&self.nodes[component.root as usize]) {
                found = found.or(Some("A heading that is a component with a state in a row"));
            }
            if let Some(what) = found.filter(|_| is_in_row) {
                return Err(later(self.body_places[n], what));
            }
        }
        Ok(())
    }

    fn each_view(&self, root: i32, is_in_row: bool, see: &mut impl FnMut(&Node, bool)) {
        let mut stack = vec![(root, is_in_row)];
        while let Some((node, is_in_row)) = stack.pop() {
            let node = &self.nodes[node as usize];
            see(node, is_in_row);
            let is_in_row = is_in_row || node.kind == NodeKind::ForEach;
            stack.extend(node.children.iter().map(|&child| (child, is_in_row)));
        }
    }

    fn written_body(&mut self, component: &'a Component) -> Result<Body> {
        let place = |local| self.page.local(local).place;
        if let Some(state) = component.states.iter().find(|state| state.source.is_some()) {
            return Err(later(place(state.local), "A state of a component that follows a source"));
        }
        if let Some(handler) = component.handlers.first() {
            return Err(later(handler.place, "`on` in a component with a state"));
        }
        let name = |local| self.page.local(local).name.as_str().into();
        let given: Vec<_> = component.parameters.iter().map(|parameter| name(parameter.local)).collect();
        let mut scope = Scope::empty();
        let locals = component.parameters.iter().map(|parameter| parameter.local);
        for (slot, local) in (0..).zip(locals.chain(component.states.iter().map(|state| state.local))) {
            scope.bind(local, Bound::State(slot));
        }
        scope.is_component_s();
        self.page_s_names = self.function_names(component, scope.clone());
        let mut values = Vec::with_capacity(component.states.len());
        for state in &component.states {
            let first = self.first_in_body(&state.first)?;
            values.push(ComponentValue { name: name(state.local), first, follows: false });
        }
        for one in &component.lets {
            let slot = (given.len() + values.len()) as i32;
            if let Some(expr) = self.followed(one.local, &one.value, slot, &mut scope)? {
                values.push(ComponentValue { name: name(one.local), first: FirstOf::Expr(expr), follows: true });
            }
            scope.is_component_s();
        }
        let views = self.views(&component.views, &scope, &[])?;
        let root = match views[..] {
            [root] if self.is_one_view(root) => root,
            _ => self.add(Node::new(NodeKind::Group, Vec::new(), views)),
        };
        Ok(Body { name: component.name.as_str().into(), given, values, root })
    }

    fn is_one_view(&self, node: i32) -> bool {
        let kind = self.nodes[node as usize].kind;
        kind == NodeKind::Group || kind != NodeKind::Component && !kind.is_transparent()
    }

    fn first_in_body(&mut self, first: &'a Expr) -> Result<FirstOf> {
        self.reads_environment = false;
        let code = self.code(first, &self.page_s_names.clone())?;
        if self.reads_environment {
            let mistake = later(first.place, "`env.reducedMotion` in a first value");
            return Err(Box::new(mistake.help("Read it where you use it")));
        }
        Ok(match self.folded(&code) {
            Some(value) => FirstOf::Constant(value),
            None => FirstOf::Expr(self.kept(code)),
        })
    }

    fn stands_alone(&self, apart: &Apart, known: (usize, usize, usize), place: Place) -> Result<()> {
        if !apart.the_engine_writes.is_empty() {
            return Err(later(place, "A state of a component that the engine writes"));
        }
        if !apart.keys.is_empty() || !apart.loads.is_empty() || self.handlers.len() > known.2 {
            return Err(later(place, "A key that a component with a state takes"));
        }
        let is_whole = |action: &Action| action.overlap == Overlap::Together && !waits(&action.ops);
        if !apart.heard.is_empty() || !apart.waiting.is_empty() || !self.actions[known.0..].iter().all(is_whole) {
            return Err(later(place, "A timer or a wait in a component with a state"));
        }
        match self.nodes[known.1..].iter().find_map(is_later) {
            Some(what) => Err(later(place, what)),
            None => Ok(()),
        }
    }
}

struct Apart<'a> {
    opened: ComponentId,
    is_in_body: bool,
    page_s_names: Scope<'a>,
    using: Option<&'a Use>,
    at: Place,
    known_functions: HashMap<(FunctionId, Vec<LocalId>, bool), i32>,
    open_functions: Vec<i32>,
    known_actions: HashMap<Action, i32>,
    listed: Vec<(LocalId, usize)>,
    lists: Vec<(*const checked::For<View>, usize, i32)>,
    known_rows: HashMap<usize, Rows>,
    in_milliseconds: Vec<i32>,
    the_engine_writes: Vec<i32>,
    keys: Vec<KeyTaken<'a>>,
    loads: Vec<Loads<'a>>,
    heard: Vec<actions::Apart<'a>>,
    waiting: Vec<Waiting<'a>>,
    branches: Vec<Branch<'a>>,
    within: usize,
    is_upright: bool,
    asks_direction: bool,
    scrolls: Option<NodeKind>,
    scroll_around: Option<ScrollAround<'a>>,
    rows: Option<Vec<Instr>>,
}

impl<'a> Apart<'a> {
    fn of(opened: ComponentId, at: Place, is_upright: bool) -> Apart<'a> {
        Apart {
            opened,
            is_in_body: true,
            page_s_names: Scope::empty(),
            using: None,
            at,
            known_functions: HashMap::new(),
            open_functions: Vec::new(),
            known_actions: HashMap::new(),
            listed: Vec::new(),
            lists: Vec::new(),
            known_rows: HashMap::new(),
            in_milliseconds: Vec::new(),
            the_engine_writes: Vec::new(),
            keys: Vec::new(),
            loads: Vec::new(),
            heard: Vec::new(),
            waiting: Vec::new(),
            branches: Vec::new(),
            within: 0,
            is_upright,
            asks_direction: false,
            scrolls: None,
            scroll_around: None,
            rows: None,
        }
    }

    fn swap(&mut self, writer: &mut Writer<'a>) {
        mem::swap(&mut self.opened, &mut writer.opened);
        mem::swap(&mut self.is_in_body, &mut writer.is_in_body);
        mem::swap(&mut self.page_s_names, &mut writer.page_s_names);
        mem::swap(&mut self.using, &mut writer.using);
        mem::swap(&mut self.at, &mut writer.at);
        mem::swap(&mut self.known_functions, &mut writer.known_functions);
        mem::swap(&mut self.open_functions, &mut writer.open_functions);
        mem::swap(&mut self.known_actions, &mut writer.known_actions);
        mem::swap(&mut self.listed, &mut writer.listed);
        mem::swap(&mut self.lists, &mut writer.lists);
        mem::swap(&mut self.known_rows, &mut writer.known_rows);
        mem::swap(&mut self.in_milliseconds, &mut writer.in_milliseconds);
        mem::swap(&mut self.the_engine_writes, &mut writer.the_engine_writes);
        mem::swap(&mut self.keys, &mut writer.keys);
        mem::swap(&mut self.loads, &mut writer.loads);
        mem::swap(&mut self.heard, &mut writer.heard);
        mem::swap(&mut self.waiting, &mut writer.waiting);
        mem::swap(&mut self.branches, &mut writer.branches);
        mem::swap(&mut self.within, &mut writer.within);
        mem::swap(&mut self.is_upright, &mut writer.is_upright);
        mem::swap(&mut self.asks_direction, &mut writer.asks_direction);
        mem::swap(&mut self.scrolls, &mut writer.scrolls);
        mem::swap(&mut self.scroll_around, &mut writer.scroll_around);
        mem::swap(&mut self.rows, &mut writer.rows);
    }
}

fn waits(ops: &[ActionOp]) -> bool {
    ops.iter().any(|op| match op {
        ActionOp::Timer { .. }
        | ActionOp::CancelTimer { .. }
        | ActionOp::AwaitHost { .. }
        | ActionOp::AwaitGroup { .. } => true,
        ActionOp::Animate { ops, .. } => waits(ops),
        ActionOp::IfElse { then, otherwise, .. } => waits(then) || waits(otherwise),
        _ => false,
    })
}

fn is_later(node: &Node) -> Option<&'static str> {
    if matches!(node.kind, NodeKind::List | NodeKind::Hlist) {
        return Some("A List in a component with a state");
    }
    node.props.iter().find_map(|prop| match prop.key {
        PropKey::Binding => Some("A control bound to a state of a component"),
        PropKey::ScrollBinding | PropKey::GeometryBinding => Some("A state of a component that the engine writes"),
        PropKey::OnMove | PropKey::MoveKeys => Some(".onMove in a component with a state"),
        PropKey::LoadMore => Some(".onLoadMore in a component with a state"),
        PropKey::MatchedGeometry => Some(".matched in a component with a state"),
        _ => None,
    })
}

fn is_later_in_a_row(node: &Node) -> Option<&'static str> {
    node.props.iter().find_map(|prop| match prop.key {
        PropKey::Id => Some(".id in a component with a state in a row"),
        PropKey::Section => Some(".section in a component with a state in a row"),
        PropKey::Sticky => Some(".sticky in a component with a state in a row"),
        PropKey::MoveDisabled => Some(".moveDisabled in a component with a state in a row"),
        _ => None,
    })
}

fn can_head(node: &Node) -> bool {
    node.prop(PropKey::AccessibilityRole).is_some_and(|role| match role {
        PropValue::Constant(role) => role.as_str() == Some("heading"),
        _ => true,
    })
}
