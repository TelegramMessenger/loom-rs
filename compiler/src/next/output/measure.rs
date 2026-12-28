use loom_page::Value;

use super::Writer;
use super::checked::{
    self, Block, Case, Condition, Expr, ExprKind, FunctionBody, LocalId, Modifier, Page, Value as Given, View,
};
use super::scope::{Bound, Scope};
use crate::next::place::Place;

const DEEPEST: usize = 64;

pub(super) fn each_part<'a>(e: &'a Expr, visit: &mut impl FnMut(&'a Expr)) {
    use ExprKind::*;
    match &e.kind {
        Nil
        | Bool(_)
        | Int(_)
        | Number(_)
        | Percent(_)
        | Pixels(_)
        | Color(_)
        | Text(_)
        | Cases
        | App { .. }
        | Local(_)
        | Constant(_)
        | Environment(_) => {}
        Join(parts) | List(parts) | Record(parts) => parts.iter().for_each(visit),
        Dictionary(pairs) => pairs.iter().for_each(|(key, value)| {
            visit(key);
            visit(value);
        }),
        Copy { of, changes } => {
            visit(of);
            changes.iter().for_each(|(_, value)| visit(value));
        }
        Case { holds, .. } => holds.iter().for_each(|held| visit(held)),
        Make { given, .. } => given.iter().for_each(|given| {
            if let Given::Expr(e) = &given.value {
                visit(e);
            }
        }),
        Field { of, .. } | Widen(of) | Unary(_, of) => visit(of),
        Index { of, at } | Key { of, at } | Binary(_, of, at) => {
            visit(of);
            visit(at);
        }
        Choose { condition, then, otherwise } => {
            visit(condition);
            visit(then);
            visit(otherwise);
        }
        Switch(switch) => {
            visit(&switch.value);
            switch.cases.iter().for_each(|case| visit(&case.body));
            switch.otherwise.iter().for_each(visit);
        }
        Lambda { body, .. } => visit(body),
        Call { given, .. } => given.iter().flatten().for_each(visit),
    }
}

pub(super) fn size(e: &Expr) -> usize {
    let mut size = usize::from(!matches!(e.kind, ExprKind::Widen(_)));
    each_part(e, &mut |part| size += self::size(part));
    size
}

pub(super) fn uses(e: &Expr, local: LocalId) -> usize {
    if e.kind == ExprKind::Local(local) {
        return 1;
    }
    let mut count = 0;
    each_part(e, &mut |part| count += uses(part, local));
    if matches!(e.kind, ExprKind::Lambda { .. }) { count * 2 } else { count }
}

pub(super) fn uses_of_field(e: &Expr, local: LocalId, field: &str) -> usize {
    if let ExprKind::Field { of, name, .. } = &e.kind
        && of.kind == ExprKind::Local(local)
    {
        return usize::from(**name == *field);
    }
    let mut count = 0;
    each_part(e, &mut |part| count += uses_of_field(part, local, field));
    if matches!(e.kind, ExprKind::Lambda { .. }) { count * 2 } else { count }
}

pub(super) fn calls(e: &Expr) -> bool {
    let mut found = matches!(e.kind, ExprKind::Call { .. });
    each_part(e, &mut |part| found = found || calls(part));
    found
}

pub(super) fn may_fail(e: &Expr) -> bool {
    let mut found = matches!(e.kind, ExprKind::Call { .. } | ExprKind::Index { .. });
    each_part(e, &mut |part| found = found || may_fail(part));
    found
}

pub(super) fn has_index_at(e: &Expr, place: Place) -> bool {
    let mut found = matches!(&e.kind, ExprKind::Index { at, .. } if at.place == place);
    each_part(e, &mut |part| found = found || has_index_at(part, place));
    found
}

pub(super) fn held<B>(case: &Case<B>) -> Option<LocalId> {
    case.patterns.iter().find_map(|pattern| pattern.holds)
}

impl<'a> Writer<'a> {
    pub(super) fn is_plain(&self, e: &Expr, scope: &Scope<'a>) -> bool {
        self.is_plain_within(e, scope, DEEPEST)
    }

    fn is_plain_within(&self, e: &Expr, scope: &Scope<'a>, depth: usize) -> bool {
        use ExprKind::*;
        let Some(depth) = depth.checked_sub(1) else { return false };
        match &e.kind {
            Nil | Bool(_) | Int(_) | Number(_) | Percent(_) | Color(_) | Text(_) => true,
            Case { holds: None, .. } => true,
            Make { given, .. } => given.is_empty(),
            App { kind, .. } => *kind != checked::AppName::String,
            Constant(id) => {
                let value = self.constants[id.0 as usize].as_ref();
                value.is_some_and(|value| !matches!(value, Value::List(_) | Value::Record(_)))
            }
            Field { of, .. } | Widen(of) => self.is_plain_within(of, scope, depth),
            Local(id) => scope.bound(*id).is_some_and(|bound| self.is_plain_bound(&bound, depth)),
            _ => false,
        }
    }

    fn is_plain_bound(&self, bound: &Bound<'a>, depth: usize) -> bool {
        match bound {
            Bound::State(_) | Bound::Local(_) | Bound::Fixed(_) => true,
            Bound::Given(e, scope) => self.is_plain_within(e, scope, depth),
            Bound::Payload(of) => self.is_plain_bound(of, depth),
            Bound::Part(_, _, Some(_)) => true,
            Bound::Part(target, scope, None) => target.steps.is_empty() && scope.bound(target.local).is_some(),
            Bound::Held(..) | Bound::Follows(..) => true,
            Bound::Lost | Bound::Event(_) => false,
        }
    }
}

pub(super) struct Counts {
    direct: Vec<usize>,
    through: Vec<Vec<Through>>,
    depths: Vec<usize>,
    most: Vec<usize>,
}

struct Through {
    to: LocalId,
    times: usize,
    is_path: bool,
}

const MANY: usize = 9;
const NESTED: usize = 1000;

fn is_path(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Local(_) => true,
        ExprKind::Field { of, .. } | ExprKind::Widen(of) => is_path(of),
        _ => false,
    }
}

impl Counts {
    pub fn of(page: &Page) -> Counts {
        let count = page.locals.len();
        let mut counts = Counts {
            direct: vec![0; count],
            through: std::iter::repeat_with(Vec::new).take(count).collect(),
            depths: vec![0; count],
            most: Vec::new(),
        };
        for component in &page.components {
            for parameter in &component.parameters {
                parameter.default.iter().for_each(|value| counts.add(value, 0, Some(parameter.local)));
            }
            component.states.iter().flat_map(|state| &state.source).for_each(|source| counts.add(source, 0, None));
            component.lets.iter().for_each(|one| counts.add(&one.value, 0, Some(one.local)));
            counts.views(page, &component.views, 0);
        }
        for function in &page.functions {
            if let FunctionBody::Value { lets, result } = &function.body {
                lets.iter().map(|one| &one.value).chain([result]).for_each(|value| counts.add(value, 0, None));
            }
        }
        let mut most = vec![None; count];
        for local in 0..count {
            counts.find_most(local, &mut most, NESTED);
        }
        counts.most = most.into_iter().map(|most| most.unwrap_or(MANY)).collect();
        counts
    }

    pub fn most(&self, local: LocalId) -> usize {
        self.most[local.0 as usize]
    }

    fn find_most(&self, local: usize, known: &mut [Option<usize>], depth: usize) -> usize {
        if let Some(most) = known[local] {
            return most;
        }
        let Some(depth) = depth.checked_sub(1) else { return MANY };
        known[local] = Some(MANY);
        let mut most = self.direct[local];
        for through in &self.through[local] {
            let there = self.find_most(through.to.0 as usize, known, depth);
            most = MANY.min(most + through.times * if through.is_path { there } else { there.min(1) });
        }
        known[local] = Some(most);
        most
    }

    fn add(&mut self, e: &Expr, depth: usize, to: Option<LocalId>) {
        let is_path = is_path(e);
        self.within(e, depth, to.map(|to| (to, is_path)));
    }

    fn within(&mut self, e: &Expr, depth: usize, to: Option<(LocalId, bool)>) {
        match &e.kind {
            ExprKind::Local(local) => {
                let at = local.0 as usize;
                let times = if depth > self.depths[at] { 2 } else { 1 };
                match to {
                    Some((to, is_path)) => self.through[at].push(Through { to, times, is_path }),
                    None => self.direct[at] += times,
                }
            }
            ExprKind::Lambda { names, body } => {
                names.iter().for_each(|name| self.depths[name.0 as usize] = depth + 1);
                self.within(body, depth + 1, to);
            }
            _ => each_part(e, &mut |part| self.within(part, depth, to)),
        }
    }

    fn views(&mut self, page: &Page, views: &[View], depth: usize) {
        for view in views {
            self.view(page, view, depth);
        }
    }

    fn block(&mut self, page: &Page, block: &Block, depth: usize) {
        block.names.iter().for_each(|name| self.depths[name.0 as usize] = depth);
        self.views(page, &block.views, depth);
    }

    fn given(&mut self, given: &[checked::Given], depth: usize) {
        for given in given {
            if let Given::Expr(value) = &given.value {
                self.add(value, depth, None);
            }
        }
    }

    fn modifiers(&mut self, page: &Page, modifiers: &[Modifier], depth: usize) {
        for modifier in modifiers {
            match modifier {
                Modifier::BuiltIn { given, block, .. } => {
                    self.given(given, depth);
                    block.iter().for_each(|block| self.block(page, block, depth));
                }
                Modifier::On { given, .. } => self.given(given, depth),
                Modifier::Extern { given, .. } => given.iter().flatten().for_each(|value| self.add(value, depth, None)),
                Modifier::Environment { .. } => {}
            }
        }
    }

    fn view(&mut self, page: &Page, view: &View, depth: usize) {
        match view {
            View::BuiltIn(view) => {
                self.given(&view.given, depth);
                view.block.iter().for_each(|block| self.block(page, block, depth));
                self.modifiers(page, &view.modifiers, depth);
            }
            View::Component(used) => {
                for (parameter, given) in page.component(used.component).parameters.iter().zip(&used.given) {
                    if let Some(Given::Expr(value)) = given {
                        self.add(value, depth, Some(parameter.local));
                    }
                }
                self.views(page, &used.content, depth);
                used.slots.iter().flatten().for_each(|block| self.block(page, block, depth));
                self.modifiers(page, &used.modifiers, depth);
            }
            View::If(branch) => {
                for condition in &branch.conditions {
                    match condition {
                        Condition::Is(value) => self.add(value, depth, None),
                        Condition::Has(one) => {
                            self.depths[one.local.0 as usize] = depth;
                            self.add(&one.value, depth, None);
                            self.add(&one.value, depth, Some(one.local));
                        }
                    }
                }
                self.views(page, &branch.then, depth);
                self.views(page, &branch.otherwise, depth);
            }
            View::For { each, .. } => {
                self.add(&each.list, depth, None);
                [Some(each.item), each.index].into_iter().flatten().for_each(|name| {
                    self.depths[name.0 as usize] = depth + 1;
                });
                each.key.iter().for_each(|key| self.add(key, depth + 1, None));
                self.views(page, &each.body, depth + 1);
            }
            View::Switch(switch) => {
                self.add(&switch.value, depth, None);
                self.add(&switch.value, depth, None);
                switch.cases.iter().map(|case| &case.body).chain(&switch.otherwise).for_each(|body| {
                    self.views(page, body, depth);
                });
            }
            View::Let(one) => {
                self.depths[one.local.0 as usize] = depth;
                self.add(&one.value, depth, Some(one.local));
            }
            View::Slot { given, otherwise, .. } => {
                given.iter().for_each(|value| self.add(value, depth, None));
                self.views(page, otherwise, depth);
            }
            View::Content(_) => {}
        }
    }
}
