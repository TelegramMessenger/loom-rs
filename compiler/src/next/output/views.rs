use std::rc::Rc;

use loom_page::{Instr, Node, NodeKind, Prop, PropKey, PropValue, Value};

use super::checked::{
    self, BuiltIn, Component, Condition, Expr, For, If, Let, Modifier, Switch, Target, Use, Value as Written, View,
};
use super::controls::{Control, written};
use super::events::Branch;
use super::made::given;
use super::measure::held;
use super::scope::{Bound, Inside, Row, Scope};
use super::{MOST_LOCALS, MOST_VIEWS, Result, ScrollAround, Writer, later, too_long};
use crate::next::mistake::Mistake;
use crate::next::place::Place;

const TOGETHER: usize = 64;

#[derive(Clone)]
pub(super) struct Layer<'a> {
    pub modifiers: &'a [Modifier],
    pub scope: Scope<'a>,
}

pub(super) struct Held {
    base: i32,
    values: Vec<i32>,
}

impl Held {
    pub fn new(base: i32) -> Held {
        Held { base, values: Vec::new() }
    }

    pub fn hold(&mut self, expr: i32, place: Place) -> Result<()> {
        if self.base + self.values.len() as i32 >= MOST_LOCALS {
            return Err(too_long(place));
        }
        self.values.push(expr);
        Ok(())
    }
}

fn load(modifier: &Modifier) -> Option<Place> {
    match modifier {
        Modifier::On { name: "onLoadMore", place, .. } => Some(*place),
        _ => None,
    }
}

pub(super) fn is_view(view: &View) -> bool {
    !matches!(view, View::Let(_))
}

impl<'a> Writer<'a> {
    fn around(&mut self, held: Held, mut children: Vec<i32>) -> Vec<i32> {
        if children.is_empty() {
            return children;
        }
        for (n, values) in held.values.chunks(TOGETHER).enumerate().rev() {
            let props = values.iter().map(|&value| Prop::new(PropKey::Items, PropValue::Expr(value))).collect();
            let mut node = Node::new(NodeKind::Bind, props, children);
            node.locals = (held.base as usize + n * TOGETHER) as u8;
            children = vec![self.add(node)];
        }
        children
    }

    pub(super) fn component_views(&mut self, component: &'a Component, scope: Scope<'a>) -> Result<Vec<i32>> {
        self.with_lets(component, Held::new(scope.count), scope, &[])
    }

    fn with_lets(
        &mut self,
        component: &'a Component,
        mut held: Held,
        mut scope: Scope<'a>,
        layers: &[Layer<'a>],
    ) -> Result<Vec<i32>> {
        for one in &component.lets {
            self.let_view(one, &mut scope, &mut held)?;
            scope.is_component_s();
        }
        let views = self.layered(&component.views, &scope, layers)?;
        Ok(self.around(held, views))
    }

    fn let_view(&mut self, one: &'a Let, scope: &mut Scope<'a>, held: &mut Held) -> Result<()> {
        let from = scope.clone();
        self.name_value(one.local, &one.value, &from, scope, held)
    }

    fn layered(&mut self, list: &'a [View], scope: &Scope<'a>, layers: &[Layer<'a>]) -> Result<Vec<i32>> {
        if layers.is_empty() {
            return self.views(list, scope, layers);
        }
        let mut views = list.iter().filter(|view| is_view(view));
        match (views.next(), views.next()) {
            (None, _) => Ok(Vec::new()),
            (Some(one), None) if !matches!(one, View::For { .. }) => self.views(list, scope, layers),
            _ => {
                let children = self.views(list, scope, &[])?;
                let mut props = self.stack_s_props();
                self.modifiers(NodeKind::Vstack, &[], scope, layers, None, &mut props)?;
                Ok(vec![self.add(Node::new(NodeKind::Vstack, props, children))])
            }
        }
    }

    pub(super) fn stack_s_props(&self) -> Vec<Prop> {
        vec![
            Prop::new(PropKey::Spacing, PropValue::Constant(Value::Int(0))),
            Prop::new(PropKey::Align, PropValue::Constant(Value::string("leading"))),
        ]
    }

    pub(super) fn views(&mut self, list: &'a [View], scope: &Scope<'a>, layers: &[Layer<'a>]) -> Result<Vec<i32>> {
        let mut out = Vec::new();
        for (at, view) in list.iter().enumerate() {
            if matches!(view, View::Let(one) if self.listed.contains(&(one.local, scope.component()))) {
                continue;
            }
            if is_view(view) {
                out.extend(self.view(view, scope, layers)?);
                continue;
            }
            out.extend(self.named_views(&list[at..], scope, layers)?);
            break;
        }
        Ok(out)
    }

    fn named_views(&mut self, list: &'a [View], scope: &Scope<'a>, layers: &[Layer<'a>]) -> Result<Vec<i32>> {
        let lets = list.iter().take_while(|view| !is_view(view)).count();
        let (mut held, mut scope) = (Held::new(scope.count), scope.clone());
        for one in &list[..lets] {
            if let View::Let(one) = one {
                self.let_view(one, &mut scope, &mut held)?;
            }
        }
        let rest = self.views(&list[lets..], &scope, layers)?;
        Ok(self.around(held, rest))
    }

    pub(super) fn has_room_for_views(&self) -> Result<()> {
        if self.visited.max(self.nodes.len()) <= MOST_VIEWS {
            return Ok(());
        }
        let Some(used) = self.using else { return Err(too_long(self.at)) };
        let name = &self.page.component(used.component).name;
        let why = format!("This page gets more than 200,000 views, since each use of `{name}` writes it out again");
        Err(Box::new(Mistake::error(used.place, why)))
    }

    fn view(&mut self, view: &'a View, scope: &Scope<'a>, layers: &[Layer<'a>]) -> Result<Vec<i32>> {
        self.visited += 1;
        self.has_room_for_views()?;
        self.levels += 1;
        if self.levels > self.deepest.0 {
            self.deepest = (self.levels, place(view));
        }
        let written = self.view_itself(view, scope, layers)?;
        self.levels -= 1;
        Ok(written)
    }

    fn view_itself(&mut self, view: &'a View, scope: &Scope<'a>, layers: &[Layer<'a>]) -> Result<Vec<i32>> {
        match view {
            View::Let(_) => Ok(Vec::new()),
            View::BuiltIn(view) => self.built_in_view(view, scope, layers),
            View::Component(used) => self.expanded(used, scope, layers),
            View::If(branch) => self.if_view(branch, scope, layers),
            View::Switch(switch) => self.switch_view(switch, scope, layers),
            View::For { each, on_move } => self.for_view(each, on_move.as_ref(), scope),
            View::Content(_) => match scope.inside.clone() {
                Some(inside) => self.layered(&inside.used.content, &inside.user.at(scope.count), layers),
                None => Ok(Vec::new()),
            },
            View::Slot { slot, given, otherwise, .. } => self.slot_view(*slot, given, otherwise, scope, layers),
        }
    }

    fn slot_view(
        &mut self,
        slot: usize,
        given: &'a [Expr],
        otherwise: &'a [View],
        scope: &Scope<'a>,
        layers: &[Layer<'a>],
    ) -> Result<Vec<i32>> {
        let block = scope.inside.as_ref().and_then(|inside| {
            let block = inside.used.slots.get(slot)?.as_ref()?;
            Some((block, inside.user.at(scope.count)))
        });
        let Some((block, mut user)) = block else { return self.layered(otherwise, scope, layers) };
        let mut held = Held::new(scope.count);
        for (name, value) in block.names.iter().zip(given) {
            self.name_value(*name, value, scope, &mut user, &mut held)?;
        }
        let views = self.layered(&block.views, &user, layers)?;
        Ok(self.around(held, views))
    }

    fn expanded(&mut self, used: &'a Use, scope: &Scope<'a>, layers: &[Layer<'a>]) -> Result<Vec<i32>> {
        let component = self.page.component(used.component);
        if !component.states.is_empty() {
            return self.instance(used, scope, layers);
        }
        let mut held = Held::new(scope.count);
        self.uses += 1;
        let mut inside = Scope::within(Inside { number: self.uses, used, user: scope.clone() }, scope.count);
        for (parameter, given) in component.parameters.iter().zip(&used.given) {
            inside.is_component_s();
            let local = parameter.local;
            match (given, &parameter.default) {
                (Some(checked::Value::Binding(target)), _) => {
                    let bound = scope.bound(target.local).filter(|_| target.steps.is_empty());
                    inside.bind(local, bound.unwrap_or_else(|| Bound::Part(target, scope.clone(), None)));
                }
                (Some(checked::Value::Expr(value)), _) => {
                    self.name_value(local, value, scope, &mut inside, &mut held)?;
                }
                (None, Some(default)) => {
                    let from = inside.clone();
                    self.name_value(local, default, &from, &mut inside, &mut held)?;
                }
                (None, None) => return Err(later(used.place, "A missing parameter")),
            }
        }
        inside.is_component_s();
        let mut all = Vec::with_capacity(layers.len() + 1);
        if !used.modifiers.is_empty() {
            all.push(Layer { modifiers: &used.modifiers, scope: scope.clone() });
        }
        all.extend(layers.iter().cloned());
        self.deeper(used.place)?;
        self.using = Some(used);
        let views = self.with_lets(component, held, inside, &all);
        self.depth -= 1;
        views
    }

    fn if_view(&mut self, branch: &'a If<View>, scope: &Scope<'a>, layers: &[Layer<'a>]) -> Result<Vec<i32>> {
        let (mut held, mut scope) = (Held::new(scope.count), scope.clone());
        let test = self.shows(&branch.conditions, &mut scope, &mut held)?;
        let is_plain = branch.conditions.iter().all(|condition| matches!(condition, Condition::Is(_)));
        let conditions = is_plain.then_some(&branch.conditions[..]);
        let from = scope.out_of_rows();
        let within = |is_then: bool| Branch { conditions, scope: from.clone(), is_then };
        let views = self.either(
            test,
            |this| this.behind(within(true), |this| this.layered(&branch.then, &scope, layers)),
            |this| this.behind(within(false), |this| this.layered(&branch.otherwise, &scope, layers)),
        )?;
        Ok(self.around(held, views))
    }

    fn shows(&mut self, conditions: &'a [Condition], scope: &mut Scope<'a>, held: &mut Held) -> Result<Vec<Instr>> {
        let mut tests: Vec<Vec<Instr>> = Vec::new();
        for condition in conditions {
            let one = match condition {
                Condition::Is(e) => {
                    tests.push(self.code(e, scope)?);
                    continue;
                }
                Condition::Has(one) => one,
            };
            if self.is_plain(&one.value, scope) {
                let given = Bound::Given(&one.value, scope.clone());
                scope.bind(one.local, given);
            } else {
                let code = self.code(&one.value, scope)?;
                let code = self.guarded(&mut tests, code, Value::Null)?;
                held.hold(self.kept(code), one.value.place)?;
                scope.push(one.local);
            }
            let mut test = Vec::new();
            self.is_there(one.local, scope, &mut test)?;
            tests.push(test);
        }
        self.all(tests)
    }

    fn behind(&mut self, branch: Branch<'a>, views: impl FnOnce(&mut Self) -> Result<Vec<i32>>) -> Result<Vec<i32>> {
        self.branches.push(branch);
        let views = views(self);
        self.branches.pop();
        views
    }

    fn either(
        &mut self,
        test: Vec<Instr>,
        then: impl FnOnce(&mut Self) -> Result<Vec<i32>>,
        otherwise: impl FnOnce(&mut Self) -> Result<Vec<i32>>,
    ) -> Result<Vec<i32>> {
        let condition = match self.settled(test) {
            PropValue::Constant(value) => return if value.is_truthy() { then(self) } else { otherwise(self) },
            condition => condition,
        };
        let then = then(self)?;
        let mut children = vec![self.group(then)];
        let otherwise = otherwise(self)?;
        if !otherwise.is_empty() {
            children.push(self.group(otherwise));
        }
        Ok(vec![self.conditional(condition, children)])
    }

    fn group(&mut self, views: Vec<i32>) -> i32 {
        self.add(Node::new(NodeKind::Group, Vec::new(), views))
    }

    fn conditional(&mut self, condition: PropValue, children: Vec<i32>) -> i32 {
        self.add(Node::new(NodeKind::Conditional, vec![Prop::new(PropKey::Condition, condition)], children))
    }

    fn switch_view(
        &mut self,
        switch: &'a Switch<Vec<View>>,
        scope: &Scope<'a>,
        layers: &[Layer<'a>],
    ) -> Result<Vec<i32>> {
        if self.is_plain(&switch.value, scope) {
            let subject = Rc::new(Bound::Given(&switch.value, scope.clone()));
            return self.case_view(switch, &subject, 0, scope, layers);
        }
        let mut held = Held::new(scope.count);
        let value = self.expression(&switch.value, scope)?;
        held.hold(value, switch.value.place)?;
        let subject = Rc::new(Bound::Local(scope.count));
        let views = self.case_view(switch, &subject, 0, &scope.at(scope.count + 1), layers)?;
        Ok(self.around(held, views))
    }

    fn case_view(
        &mut self,
        switch: &'a Switch<Vec<View>>,
        subject: &Rc<Bound<'a>>,
        at: usize,
        scope: &Scope<'a>,
        layers: &[Layer<'a>],
    ) -> Result<Vec<i32>> {
        let Some(case) = switch.cases.get(at) else {
            return self.layered(switch.otherwise.as_deref().unwrap_or_default(), scope, layers);
        };
        let mut inside = scope.clone();
        if let Some(holds) = held(case) {
            inside.bind(holds, Bound::Payload(subject.clone()));
        }
        if at + 1 == switch.cases.len() && switch.otherwise.is_none() {
            return self.layered(&case.body, &inside, layers);
        }
        let mut test = Vec::new();
        self.is_case(case, &switch.value.ty, subject, scope.count, &mut test)?;
        let within = Branch { conditions: None, scope: Scope::empty(), is_then: true };
        self.behind(within, |this| {
            this.either(
                test,
                |this| this.layered(&case.body, &inside, layers),
                |this| this.case_view(switch, subject, at + 1, scope, layers),
            )
        })
    }

    fn for_view(
        &mut self,
        each: &'a For<View>,
        on_move: Option<&'a checked::Action>,
        scope: &Scope<'a>,
    ) -> Result<Vec<i32>> {
        let base = scope.count;
        let mut inside = scope.clone();
        inside.push(each.item);
        match each.index {
            Some(index) => {
                inside.push(index);
            }
            None => inside.count += 1,
        }
        if inside.count > MOST_LOCALS {
            return Err(too_long(each.place));
        }
        let is_this =
            |known: &&(*const For<View>, usize, i32)| std::ptr::eq(known.0, each) && known.1 == scope.component();
        let listed = self.lists.iter().find(is_this).map(|(.., local)| *local);
        let items = match listed {
            Some(local) => PropValue::Expr(self.intern(vec![Instr::Local(local)])),
            None => self.looped(&each.list, scope)?,
        };
        let key = match &each.key {
            Some(key) => self.value(key, &inside)?,
            None => PropValue::Expr(self.intern(vec![Instr::Local(base)])),
        };
        inside.row = Some(Rc::new(Row { key: each.key.as_ref(), item: each.item, scope: inside.clone() }));
        let children = self.views(&each.body, &inside, &[])?;
        let mut props = vec![Prop::new(PropKey::Items, items), Prop::new(PropKey::Key, key)];
        if let Some(action) = on_move {
            let moves = self.moved(each, action, scope)?;
            props.push(Prop::new(PropKey::OnMove, PropValue::Action(moves)));
            if !action.names.is_empty() {
                props.push(Prop::new(PropKey::MoveKeys, PropValue::Constant(Value::Bool(true))));
            }
        }
        let mut node = Node::new(NodeKind::ForEach, props, children);
        node.locals = base as u8;
        Ok(vec![self.add(node)])
    }

    pub(super) fn slot_of(&self, target: &'a Target, scope: &Scope<'a>) -> Option<i32> {
        match scope.bound(target.local)? {
            Bound::State(slot) if target.steps.is_empty() && !self.in_milliseconds.contains(&slot) => Some(slot),
            Bound::Part(part, inside, _) if target.steps.is_empty() => self.slot_of(part, &inside),
            _ => None,
        }
    }

    fn kind_of(&mut self, view: &'a BuiltIn, scope: &Scope<'a>) -> Result<NodeKind> {
        use NodeKind as K;
        let kind = match view.name {
            "VStack" => K::Vstack,
            "HStack" => K::Hstack,
            "ZStack" => K::Zstack,
            "Grid" => K::Grid,
            "Wrap" => K::Wrap,
            "ViewThatFits" => K::Fits,
            "Group" => K::Group,
            "Spacer" if given(&view.given, "min").is_some() => K::Zstack,
            "Spacer" => K::Spacer,
            "Divider" => K::Divider,
            "Text" => K::Text,
            "Rectangle" | "Path" => K::Rect,
            "Circle" => K::Circle,
            "Image" => K::Image,
            "Surface" | "Port" => K::Media,
            "Button" => K::Button,
            "Toggle" => K::Toggle,
            "CheckBox" => K::CheckBox,
            "RadioButton" => K::RadioButton,
            "Slider" => K::Slider,
            "Segments" => K::Segments,
            "ComboBox" => K::ComboBox,
            "Progress" => K::Progress,
            "Spinner" => K::Spinner,
            "TextField" => K::TextField,
            "ScrollView" => K::Scroll,
            "List" => K::List,
            "Pager" => K::Hscroll,
            name => return Err(later(view.place, name)),
        };
        let Some(axis) = given(&view.given, "axis") else { return Ok(kind) };
        match (kind, self.constant(axis, scope)?.as_ref().and_then(Value::as_str)) {
            (kind, Some("vertical")) => Ok(kind),
            (K::Scroll, Some("horizontal")) => Ok(K::Hscroll),
            (K::List, Some("horizontal")) => Ok(K::Hlist),
            _ => Err(later(axis.place, "An axis that is worked out")),
        }
    }

    fn arguments(&mut self, kind: NodeKind, view: &'a BuiltIn, scope: &Scope<'a>, props: &mut Vec<Prop>) -> Result<()> {
        use NodeKind as K;
        use PropKey as P;
        let none = Value::Int(0);
        let plain: &[(&str, PropKey, Option<Value>)] = match kind {
            K::Vstack => {
                &[("spacing", P::Spacing, Some(none.clone())), ("alignment", P::Align, Some(Value::string("leading")))]
            }
            K::Hstack => &[("spacing", P::Spacing, Some(none.clone())), ("alignment", P::Align, None)],
            K::Zstack => &[("alignment", P::Align, None)],
            K::Grid => {
                &[("spacing", P::Spacing, Some(none.clone())), ("rowSpacing", P::RowSpacing, Some(none.clone()))]
            }
            K::Wrap => &[("spacing", P::Spacing, Some(none.clone()))],
            K::Text => &[("text", P::Text, None)],
            K::Image => &[("name", P::Image, None), ("hover", P::HoverImage, None), ("press", P::PressImage, None)],
            K::Media => &[("name", P::Image, None)],
            K::Slider | K::Progress => &[
                ("min", P::MinValue, None),
                ("max", P::MaxValue, None),
                ("step", P::Step, None),
                ("ticks", P::Ticks, None),
            ],
            K::CheckBox => &[("mixed", P::Markers, None)],
            K::TextField => &[("placeholder", P::Placeholder, None)],
            K::List | K::Hlist => &[("spacing", P::Spacing, None)],
            K::Scroll | K::Hscroll => &[("anchor", P::Anchor, None)],
            _ => &[],
        };
        for (name, key, default) in plain {
            match (given(&view.given, name), default) {
                (Some(value), _) => props.push(Prop::new(*key, self.value_of(*key, value, scope)?)),
                (None, Some(default)) => props.push(Prop::new(*key, PropValue::Constant(default.clone()))),
                (None, None) => {}
            }
        }
        let has_columns = matches!(kind, K::List | K::Hlist) && given(&view.given, "columns").is_some();
        if has_columns && given(&view.given, "spacing").is_none() {
            props.push(Prop::new(P::Spacing, PropValue::Constant(none)));
        }
        match kind {
            K::Progress => match given(&view.given, "value") {
                Some(value) => props.push(Prop::new(P::Value, self.value(value, scope)?)),
                None => return Err(later(view.place, "A Progress without a value")),
            },
            K::Scroll | K::Hscroll if view.name == "ScrollView" => {
                if let Some(Written::Binding(target)) = written(view, "offset") {
                    let slot = self.slot_of(target, scope);
                    let slot = slot.ok_or_else(|| later(view.place, "A part of a state as this offset"))?;
                    self.the_engine_writes.push(slot);
                    props.push(Prop::new(P::ScrollBinding, PropValue::Constant(Value::Int(i64::from(slot)))));
                }
            }
            K::Text if given(&view.given, "text").is_none() => self.spans(view, scope, props)?,
            K::Grid | K::List | K::Hlist => self.columns(view, scope, props)?,
            K::Wrap => self.wrap(view, scope)?,
            K::Rect if view.name == "Path" => self.path(view, scope, props)?,
            K::Zstack if view.name == "Spacer" => {
                if let Some(min) = given(&view.given, "min") {
                    self.asks_direction = true;
                    let key = if self.is_upright { P::MinHeight } else { P::MinWidth };
                    props.push(Prop::new(key, self.size(min, scope)?));
                    props.push(Prop::new(P::Grow, PropValue::Constant(Value::Int(1))));
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn wrap(&mut self, view: &'a BuiltIn, scope: &Scope<'a>) -> Result<()> {
        let gap = |this: &mut Self, name: &str| match given(&view.given, name) {
            Some(gap) => this.size(gap, scope),
            None => Ok(PropValue::Constant(Value::Int(0))),
        };
        let (spacing, row_spacing) = (gap(self, "spacing")?, gap(self, "rowSpacing")?);
        if !self.are_equal(&spacing, &row_spacing) {
            return Err(later(view.place, "A Wrap whose rows stand further apart than its views"));
        }
        let Some(side) = given(&view.given, "alignment") else { return Ok(()) };
        match self.constant(side, scope)?.as_ref().and_then(Value::as_str) {
            Some("leading") => Ok(()),
            _ => Err(later(side.place, "A Wrap with this alignment")),
        }
    }

    fn inside(&mut self, kind: NodeKind, view: &'a BuiltIn, scope: &Scope<'a>) -> Result<Vec<i32>> {
        use NodeKind as K;
        let views = view.block.as_ref().map_or(&[][..], |block| &block.views);
        let is_upright = match kind {
            K::Vstack | K::Scroll | K::List => true,
            K::Hstack | K::Hscroll | K::Hlist | K::Wrap => false,
            _ => self.is_upright,
        };
        let scrolls = match kind {
            _ if view.name == "Pager" => None,
            K::Scroll | K::List => Some(K::List),
            K::Hscroll | K::Hlist => Some(K::Hlist),
            _ => self.scrolls,
        };
        let was = (self.is_upright, self.scrolls, self.scroll_around.clone());
        let asked = self.asks_direction;
        (self.is_upright, self.scrolls) = (is_upright, scrolls);
        if matches!(kind, K::Scroll | K::Hscroll | K::List | K::Hlist) {
            self.scroll_around = Some(ScrollAround { name: view.name, place: view.place, scope: scope.clone() });
        }
        self.within += 1;
        let children = self.views(views, scope, &[]);
        self.within -= 1;
        (self.is_upright, self.scrolls, self.scroll_around) = was;
        if matches!(kind, K::Vstack | K::Scroll | K::List | K::Hstack | K::Hscroll | K::Hlist | K::Wrap) {
            self.asks_direction = asked;
        }
        children
    }

    fn built_in_view(&mut self, view: &'a BuiltIn, scope: &Scope<'a>, layers: &[Layer<'a>]) -> Result<Vec<i32>> {
        use NodeKind as K;
        let kind = self.kind_of(view, scope)?;
        let is_list = matches!(kind, K::List | K::Hlist);
        let rows = match view.modifiers.iter().chain(layers.iter().flat_map(|layer| layer.modifiers)).find_map(load) {
            Some(_) if is_list => return self.asking_list(view, kind, scope, layers),
            Some(_) if kind == K::Scroll => Some(Vec::new()),
            _ => None,
        };
        let filled = self.filled_view(view, kind, scope, layers, rows)?;
        let is_empty_group = |node: &mut Node| kind == K::Group && node.kind == kind && node.children.is_empty();
        Ok(if self.nodes.pop_if(is_empty_group).is_some() { Vec::new() } else { vec![filled] })
    }

    fn asking_list(
        &mut self,
        view: &'a BuiltIn,
        kind: NodeKind,
        scope: &Scope<'a>,
        layers: &[Layer<'a>],
    ) -> Result<Vec<i32>> {
        let views = view.block.as_ref().map_or(&[][..], |block| &block.views);
        let (mut held, mut scope) = (Held::new(scope.count), scope.clone());
        let known = (self.listed.len(), self.lists.len());
        let rows = self.count_of_rows(views, &[], &mut scope, &mut held)?;
        let list = self.filled_view(view, kind, &scope, layers, rows)?;
        self.listed.truncate(known.0);
        self.lists.truncate(known.1);
        Ok(self.around(held, vec![list]))
    }

    fn filled_view(
        &mut self,
        view: &'a BuiltIn,
        mut kind: NodeKind,
        scope: &Scope<'a>,
        layers: &[Layer<'a>],
        rows: Option<Vec<Instr>>,
    ) -> Result<i32> {
        use NodeKind as K;
        let mut props = Vec::new();
        let mut children = Vec::new();
        self.arguments(kind, view, scope, &mut props)?;
        let is_switch = matches!(kind, K::Toggle | K::CheckBox | K::RadioButton);
        let label = if is_switch { self.inside(K::Hstack, view, scope)? } else { Vec::new() };
        let changes = self.control(kind, view, scope, !label.is_empty(), &mut props)?;
        if !label.is_empty() {
            return self.labeled(view, scope, layers, Control { kind, props, changes }, label);
        }
        let title = given(&view.given, "title").filter(|_| kind == K::Button);
        if let Some(title) = title {
            let title = self.value(title, scope)?;
            children.push(self.title(title));
        }
        if !is_switch && !matches!(kind, K::Text | K::Segments | K::ComboBox) {
            children.extend(self.inside(kind, view, scope)?);
        }
        let is_list = matches!(kind, K::List | K::Hlist);
        let anchor = given(&view.given, "anchor").filter(|_| is_list);
        if is_list && self.scrolls != Some(kind) {
            children = vec![self.add(Node::new(kind, std::mem::take(&mut props), children))];
            kind = if kind == K::List { K::Scroll } else { K::Hscroll };
            if let Some(anchor) = anchor {
                props.push(Prop::new(PropKey::Anchor, self.value(anchor, scope)?));
            }
        } else if let (Some(anchor), Some(around)) = (anchor, self.scroll_around.clone())
            && self.constant(anchor, scope)? != Some(Value::string("top"))
        {
            return Err(around.takes("anchor:", anchor.place, self.page, scope));
        }
        let own = Layer { modifiers: &view.modifiers, scope: scope.clone() };
        self.rows = rows;
        if title.is_some() {
            self.titled(&own, layers, &mut props)?;
        } else {
            self.modifiers(kind, std::slice::from_ref(&own), scope, layers, changes.as_ref(), &mut props)?;
        }
        Ok(self.add(Node::new(kind, props, children)))
    }
}

pub(super) fn place(view: &View) -> Place {
    match view {
        View::BuiltIn(view) => view.place,
        View::Component(used) => used.place,
        View::If(branch) => branch.place,
        View::Switch(switch) => switch.place,
        View::For { each, .. } => each.place,
        View::Let(one) => one.value.place,
        View::Slot { place, .. } | View::Content(place) => *place,
    }
}
