use std::collections::HashMap;

use super::checked::{
    Action, Awaited, BinaryOp, Block, Called, Component, Condition, EnvironmentName, Expr, ExprKind, Function,
    FunctionBody, FunctionId, Let, Local, LocalId, LocalKind, Modifier, Page, Parameter, Slot, Type, UnaryOp, Use,
    Value, View,
};
use crate::next::check::walk::{Id, Walk};
use crate::next::place::Place;

const ENABLED: EnvironmentName = EnvironmentName::Own("enabled");
const WITHOUT_LETS: [&str; 2] = ["Pager", "Option"];

type Around = Vec<Option<LocalId>>;

struct Name {
    name: EnvironmentName,
    ty: Type,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Part {
    Constant(u32),
    Function(u32),
    Extern(u32),
}

struct Surroundings {
    names: Vec<Name>,
    needs: HashMap<Part, Vec<usize>>,
    constants: HashMap<u32, FunctionId>,
    defaults: Vec<Vec<Option<Expr>>>,
    locals: Vec<Local>,
    is_read: Vec<bool>,
    replaced: Vec<Option<LocalId>>,
    is_replaced: Option<LocalId>,
    at_the_root: Vec<Place>,
}

pub(super) fn with_values_handed_down(page: &Page) -> Option<Page> {
    if !page.changes_environment {
        return None;
    }
    let mut page = page.clone();
    let names = names(&mut page);
    let needs = needs(&mut page, &names);
    let mut handed = Surroundings {
        names,
        needs,
        constants: HashMap::new(),
        defaults: page
            .externs
            .iter()
            .map(|one| one.parameters.iter().map(|one| one.default.clone()).collect())
            .collect(),
        locals: std::mem::take(&mut page.locals),
        is_read: Vec::new(),
        replaced: Vec::new(),
        is_replaced: None,
        at_the_root: Vec::new(),
    };
    handed.is_read = vec![true; handed.locals.len()];
    handed.functions_of_constants(&mut page);
    let around: Vec<Around> =
        (0..page.components.len()).map(|id| handed.around(id != page.opened.0 as usize)).collect();
    let has_enabled = handed.names.iter().any(|known| known.name == ENABLED);
    handed.replaced = (0..page.components.len())
        .map(|id| (has_enabled && id != page.opened.0 as usize).then(|| handed.bool()))
        .collect();
    for id in 0..page.functions.len() {
        let function = &mut page.functions[id];
        match function.of {
            Some(of) => handed.walk(&around[of.0 as usize], |walk| walk.function(function)),
            None => handed.function(id as u32, function),
        }
    }
    for (id, (component, around)) in page.components.iter_mut().zip(&around).enumerate() {
        handed.is_replaced = handed.replaced[id];
        handed.component(component, around);
    }
    page.locals = handed.locals;
    Some(page)
}

fn names(page: &mut Page) -> Vec<Name> {
    let (mut set, mut read) = (vec![ENABLED], Vec::new());
    let mut see = |id: Id| match id {
        Id::Environment(name) => read.push(*name),
        Id::Sets(name) => set.push(*name),
        _ => {}
    };
    let mut walk = Walk(&mut see);
    page.components.iter_mut().for_each(|one| walk.component(one));
    page.functions.iter_mut().for_each(|one| walk.function(one));
    page.constants.iter_mut().for_each(|one| walk.expr(&mut one.value));
    page.externs.iter_mut().for_each(|one| walk.external(one));
    let mut names: Vec<Name> = Vec::new();
    for name in set {
        if read.contains(&name) && !names.iter().any(|known| known.name == name) {
            let ty = match name {
                EnvironmentName::Own(_) => Type::Bool,
                EnvironmentName::Declared(id) => page.environment(id).ty.clone(),
            };
            names.push(Name { name, ty });
        }
    }
    names
}

fn needs(page: &mut Page, names: &[Name]) -> HashMap<Part, Vec<usize>> {
    let mut parts: Vec<(Part, Vec<usize>, Vec<Part>)> = Vec::new();
    let mut add = |part: Part, visit: &mut dyn FnMut(&mut Walk)| {
        let (mut reads, mut uses) = (Vec::new(), Vec::new());
        visit(&mut Walk(&mut |id| match id {
            Id::Environment(name) => reads.extend(names.iter().position(|known| known.name == *name)),
            Id::Constant(id) => uses.push(Part::Constant(id.0)),
            Id::Function(id) => uses.push(Part::Function(id.0)),
            Id::Extern(id) => uses.push(Part::Extern(id.0)),
            _ => {}
        }));
        parts.push((part, reads, uses));
    };
    for (id, one) in (0..).zip(&mut page.constants) {
        add(Part::Constant(id), &mut |walk| walk.expr(&mut one.value));
    }
    for (id, one) in (0..).zip(&mut page.functions).filter(|(_, one)| one.of.is_none()) {
        add(Part::Function(id), &mut |walk| walk.function(one));
    }
    for (id, one) in (0..).zip(&mut page.externs) {
        add(Part::Extern(id), &mut |walk| walk.external(one));
    }
    let mut users: HashMap<Part, Vec<Part>> = HashMap::new();
    let mut open = Vec::new();
    for (part, reads, uses) in parts {
        uses.into_iter().for_each(|used| users.entry(used).or_default().push(part));
        open.extend(reads.into_iter().map(|name| (part, name)));
    }
    let mut needs: HashMap<Part, Vec<usize>> = HashMap::new();
    while let Some((part, name)) = open.pop() {
        let known = needs.entry(part).or_default();
        if !known.contains(&name) {
            known.push(name);
            open.extend(users.get(&part).into_iter().flatten().map(|user| (*user, name)));
        }
    }
    needs.values_mut().for_each(|names| names.sort_unstable());
    needs
}

impl Surroundings {
    fn local(&mut self, ty: Type, kind: LocalKind, place: Place) -> LocalId {
        self.locals.push(Local { name: String::new(), ty, kind, place });
        self.is_read.push(false);
        LocalId(self.locals.len() as u32 - 1)
    }

    fn around(&mut self, is_given: bool) -> Around {
        (0..self.names.len()).map(|at| is_given.then(|| self.given(at))).collect()
    }

    fn given(&mut self, at: usize) -> LocalId {
        self.local(self.names[at].ty.clone(), LocalKind::Parameter, Place::default())
    }

    fn bool(&mut self) -> LocalId {
        self.local(Type::Bool, LocalKind::Parameter, Place::default())
    }

    fn needs(&self, part: Part) -> &[usize] {
        self.needs.get(&part).map_or(&[], |needs| needs)
    }

    fn read(&mut self, at: usize, around: &Around, place: Place) -> Expr {
        let kind = match (around[at], self.names[at].name) {
            (Some(local), _) => {
                self.is_read[local.0 as usize] = true;
                ExprKind::Local(local)
            }
            (None, ENABLED) => ExprKind::Bool(true),
            (None, name) => ExprKind::Environment(name),
        };
        Expr { kind, ty: self.names[at].ty.clone(), place }
    }

    fn all_read(&mut self, around: &Around, place: Place) -> Vec<Expr> {
        (0..around.len()).map(|at| self.read(at, around, place)).collect()
    }

    fn hand(&mut self, part: Part, given: &mut Vec<Option<Expr>>, around: &Around, place: Place) {
        let needs = self.needs(part).to_vec();
        if let (Part::Extern(id), false) = (part, needs.is_empty()) {
            for (given, default) in given.iter_mut().zip(&self.defaults[id as usize]) {
                if given.is_none() {
                    given.clone_from(default);
                }
            }
            return;
        }
        let values: Vec<Option<Expr>> = needs.into_iter().map(|at| Some(self.read(at, around, place))).collect();
        given.splice(0..0, values);
    }

    fn value(&mut self, e: &mut Expr, around: &Around) {
        let place = e.place;
        match &mut e.kind {
            ExprKind::Environment(name) => {
                if let Some(at) = self.names.iter().position(|known| known.name == *name) {
                    *e = self.read(at, around, place);
                }
            }
            ExprKind::Constant(id) => {
                if let Some(function) = self.constants.get(&id.0).copied() {
                    let mut given = Vec::new();
                    self.hand(Part::Constant(id.0), &mut given, around, place);
                    e.kind = ExprKind::Call { what: Called::Function(function), given };
                }
            }
            ExprKind::Call { what: Called::Function(id), given } => {
                self.hand(Part::Function(id.0), given, around, place);
            }
            ExprKind::Call { what: Called::Extern(id), given } => {
                self.hand(Part::Extern(id.0), given, around, place);
            }
            _ => {}
        }
    }

    fn walk(&mut self, around: &Around, visit: impl FnOnce(&mut Walk)) {
        visit(&mut Walk(&mut |id| match id {
            Id::Inside(e) => self.value(e, around),
            Id::Awaited(Awaited::Function { function, given }) => {
                self.hand(Part::Function(function.0), given, around, Place::default());
            }
            Id::Awaited(Awaited::Extern { function, given }) => {
                self.hand(Part::Extern(function.0), given, around, Place::default());
            }
            _ => {}
        }));
    }

    fn functions_of_constants(&mut self, page: &mut Page) {
        for (id, one) in (0..).zip(&mut page.constants) {
            if self.needs(Part::Constant(id)).is_empty() {
                continue;
            }
            let nothing = Expr { kind: ExprKind::Nil, ty: one.value.ty.clone(), place: one.value.place };
            let result = std::mem::replace(&mut one.value, nothing);
            let number = page.functions.len() as u32;
            self.constants.insert(id, FunctionId(number));
            self.needs.insert(Part::Function(number), self.needs[&Part::Constant(id)].clone());
            page.functions.push(Function {
                name: one.name.clone(),
                of: None,
                is_public: false,
                waits: false,
                parameters: Vec::new(),
                result: result.ty.clone(),
                place: result.place,
                body: FunctionBody::Value { lets: Vec::new(), result },
            });
        }
    }

    fn function(&mut self, id: u32, function: &mut Function) {
        let mut around = self.around(false);
        for at in self.needs(Part::Function(id)).to_vec() {
            around[at] = Some(self.given(at));
        }
        self.walk(&around, |walk| walk.function(function));
        function.parameters.splice(0..0, parameters(&around));
    }

    fn component(&mut self, component: &mut Component, around: &Around) {
        let mut views = std::mem::take(&mut component.views);
        self.at_the_root.clear();
        if self.is_replaced.is_some() {
            turned_off_at_the_root(&views, &mut self.at_the_root);
        }
        self.walk(around, |walk| walk.component(component));
        self.views(&mut views, around, component.slots.len());
        component.views = views;
        component.parameters.splice(0..0, parameters(around));
        component.parameters.splice(0..0, parameters(&self.is_replaced.map(Some).into_iter().collect()));
        component.slots.push(Slot { name: String::new(), gives: Vec::new(), needed: false });
        let types: Vec<Type> = self.names.iter().map(|name| name.ty.clone()).collect();
        component.slots.iter_mut().for_each(|slot| drop(slot.gives.splice(0..0, types.iter().cloned())));
    }

    fn views(&mut self, views: &mut Vec<View>, around: &Around, content: usize) {
        let mut out = Vec::with_capacity(views.len());
        for mut view in views.drain(..) {
            let before = self.view(&mut view, around, content);
            out.extend(before.into_iter().map(View::Let));
            out.push(view);
        }
        *views = out;
    }

    fn view(&mut self, view: &mut View, around: &Around, content: usize) -> Vec<Let> {
        match view {
            View::BuiltIn(view) => {
                self.walk(around, |walk| walk.given(&mut view.given));
                let new = self.changed(&mut view.modifiers, around);
                self.modifiers(&mut view.modifiers, around, &new, content);
                let Some(block) = &mut view.block else { return Vec::new() };
                if !WITHOUT_LETS.contains(&view.name) {
                    self.block(block, around, &new, content);
                    return Vec::new();
                }
                let (inside, lets) = self.named(around, &new);
                self.views(&mut block.views, &inside, content);
                return self.read_ones(lets);
            }
            View::Component(used) => {
                used.given.iter_mut().flatten().for_each(|value| self.walk(around, |walk| walk.value(value)));
                used.heard.iter_mut().for_each(|heard| self.action(&mut heard.action, around));
                let is_replaced = self.is_replaced_in(used);
                let new = self.changed(&mut used.modifiers, around);
                self.modifiers(&mut used.modifiers, around, &new, content);
                let mut given: Vec<Option<Value>> =
                    self.all_read(around, used.place).into_iter().map(|value| Some(Value::Expr(value))).collect();
                new.into_iter().for_each(|(at, value)| given[at] = Some(Value::Expr(value)));
                used.given.splice(0..0, given);
                used.given.splice(0..0, is_replaced.map(|value| Some(Value::Expr(value))));
                let views = std::mem::take(&mut used.content);
                used.slots.push((!views.is_empty()).then_some(Block { names: Vec::new(), views }));
                for block in used.slots.iter_mut().flatten() {
                    let inside = self.around(true);
                    self.views(&mut block.views, &inside, content);
                    block.names.splice(0..0, inside.into_iter().flatten());
                }
            }
            View::If(branch) => {
                for condition in &mut branch.conditions {
                    let (Condition::Is(value) | Condition::Has(Let { value, .. })) = condition;
                    self.walk(around, |walk| walk.expr(value));
                }
                self.views(&mut branch.then, around, content);
                self.views(&mut branch.otherwise, around, content);
            }
            View::For { each, on_move } => {
                self.walk(around, |walk| walk.expr(&mut each.list));
                each.key.iter_mut().for_each(|key| self.walk(around, |walk| walk.expr(key)));
                self.views(&mut each.body, around, content);
                on_move.iter_mut().for_each(|action| self.action(action, around));
            }
            View::Switch(switch) => {
                self.walk(around, |walk| walk.expr(&mut switch.value));
                let bodies = switch.cases.iter_mut().map(|case| &mut case.body).chain(&mut switch.otherwise);
                bodies.for_each(|views| self.views(views, around, content));
            }
            View::Let(one) => self.walk(around, |walk| walk.expr(&mut one.value)),
            View::Slot { given, otherwise, place, .. } => {
                self.walk(around, |walk| walk.exprs(given));
                given.splice(0..0, self.all_read(around, *place));
                self.views(otherwise, around, content);
            }
            View::Content(place) => {
                let given = self.all_read(around, *place);
                *view = View::Slot { slot: content, given, otherwise: Vec::new(), place: *place };
            }
        }
        Vec::new()
    }

    fn is_replaced_in(&self, used: &Use) -> Option<Expr> {
        self.replaced[used.component.0 as usize]?;
        let kind = match self.is_replaced.filter(|_| self.at_the_root.contains(&used.place)) {
            _ if used.modifiers.iter().any(|modifier| turns_off(modifier).is_some()) => ExprKind::Bool(true),
            Some(outer) => ExprKind::Local(outer),
            None => ExprKind::Bool(false),
        };
        Some(Expr { kind, ty: Type::Bool, place: used.place })
    }

    fn action(&mut self, action: &mut Action, around: &Around) {
        self.walk(around, |walk| walk.statements(&mut action.body));
    }

    fn changed(&mut self, modifiers: &mut Vec<Modifier>, around: &Around) -> Vec<(usize, Expr)> {
        let mut new = Vec::new();
        for modifier in modifiers.iter_mut() {
            match modifier {
                Modifier::Environment { values, .. } => {
                    for (name, value) in values {
                        let Some(at) = self.names.iter().position(|known| known.name == *name) else { continue };
                        self.walk(around, |walk| walk.expr(value));
                        new.push((at, value.clone()));
                    }
                }
                Modifier::BuiltIn { name: "disabled", given, place, .. } => {
                    let Some(at) = self.names.iter().position(|known| known.name == ENABLED) else { continue };
                    let is = |kind| Expr { kind, ty: Type::Bool, place: *place };
                    let mut off = match given.first().map(|given| &given.value) {
                        Some(Value::Expr(condition)) => condition.clone(),
                        _ => is(ExprKind::Bool(true)),
                    };
                    self.walk(around, |walk| walk.expr(&mut off));
                    let mut on = is(ExprKind::Unary(UnaryOp::Not, Box::new(off)));
                    if let Some(replaced) = self.is_replaced.filter(|_| self.at_the_root.contains(place)) {
                        let replaced = is(ExprKind::Local(replaced));
                        on = is(ExprKind::Binary(BinaryOp::Or, Box::new(replaced), Box::new(on)));
                    }
                    let outside = self.read(at, around, *place);
                    new.push((at, is(ExprKind::Binary(BinaryOp::And, Box::new(outside), Box::new(on)))));
                }
                _ => {}
            }
        }
        modifiers.retain(|modifier| !matches!(modifier, Modifier::Environment { .. }));
        new
    }

    fn modifiers(&mut self, modifiers: &mut [Modifier], around: &Around, new: &[(usize, Expr)], content: usize) {
        for modifier in modifiers {
            if let Modifier::Extern { modifier: id, given, place } = modifier {
                self.hand(Part::Extern(id.0), given, around, *place);
            }
            let mut block = match modifier {
                Modifier::BuiltIn { block, .. } => block.take(),
                _ => None,
            };
            self.walk(around, |walk| walk.modifiers(std::slice::from_mut(modifier)));
            if let (Modifier::BuiltIn { block: into, .. }, Some(views)) = (modifier, &mut block) {
                self.block(views, around, new, content);
                *into = block;
            }
        }
    }

    fn named(&mut self, around: &Around, new: &[(usize, Expr)]) -> (Around, Vec<Let>) {
        let mut inside = around.clone();
        let mut lets = Vec::with_capacity(new.len());
        for (at, value) in new {
            let local = self.local(value.ty.clone(), LocalKind::Let, value.place);
            inside[*at] = Some(local);
            lets.push(Let { local, value: value.clone() });
        }
        (inside, lets)
    }

    fn read_ones(&self, lets: Vec<Let>) -> Vec<Let> {
        lets.into_iter().filter(|one| self.is_read[one.local.0 as usize]).collect()
    }

    fn block(&mut self, block: &mut Block, around: &Around, new: &[(usize, Expr)], content: usize) {
        let (inside, lets) = self.named(around, new);
        self.views(&mut block.views, &inside, content);
        let lets = self.read_ones(lets);
        block.views.splice(0..0, lets.into_iter().map(View::Let));
    }
}

fn turns_off(modifier: &Modifier) -> Option<Place> {
    match modifier {
        Modifier::BuiltIn { name: "disabled", place, .. } => Some(*place),
        _ => None,
    }
}

fn turned_off_at_the_root(views: &[View], found: &mut Vec<Place>) {
    let mut views = views.iter().filter(|view| !matches!(view, View::Let(_)));
    let (Some(root), None) = (views.next(), views.next()) else { return };
    match root {
        View::BuiltIn(view) => found.extend(view.modifiers.iter().filter_map(turns_off)),
        View::Component(used) => {
            found.push(used.place);
            found.extend(used.modifiers.iter().filter_map(turns_off));
        }
        View::If(branch) => {
            turned_off_at_the_root(&branch.then, found);
            turned_off_at_the_root(&branch.otherwise, found);
        }
        View::Switch(switch) => {
            let bodies = switch.cases.iter().map(|case| &case.body).chain(&switch.otherwise);
            bodies.for_each(|views| turned_off_at_the_root(views, found));
        }
        _ => {}
    }
}

fn parameters(around: &Around) -> Vec<Parameter> {
    around.iter().flatten().map(|local| Parameter { local: *local, default: None }).collect()
}
