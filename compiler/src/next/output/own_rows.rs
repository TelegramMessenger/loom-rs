use loom_page::{ActionOp, Instr};

use super::actions::{Asked, Ops, each_body};
use super::checked::{Called, Expr, ExprKind, For, FunctionBody, LocalId, Statement, Step, Target, View};
use super::follows::{Follows, Origin, has_own_key};
use super::scope::{Bound, Gone, Scope};
use super::waits::Flow;
use super::{Result, Writer};

type Path<'a> = (i32, Vec<Option<&'a str>>);

pub(super) struct OwnRow<'a> {
    each: &'a For<View>,
    user: Scope<'a>,
    item: i32,
    gone: Vec<Gone>,
}

#[derive(PartialEq)]
enum Change {
    Nothing,
    Key,
    Place,
}

fn change_by(write: &Path, list: &Path, key: Option<&str>) -> Change {
    let (write, list) = match write.0 == list.0 {
        true => (&write.1, &list.1),
        false => return Change::Nothing,
    };
    if write.iter().zip(list).any(|(a, b)| a != b) {
        return Change::Nothing;
    }
    if write.len() <= list.len() {
        return Change::Place;
    }
    match write.get(list.len() + 1) {
        Some(field) if key.is_some() && *field != key => Change::Nothing,
        _ => Change::Key,
    }
}

fn first_field(key: &Expr, item: LocalId) -> Option<&str> {
    match &key.kind {
        ExprKind::Field { of, name, .. } if of.kind == ExprKind::Local(item) => Some(name),
        ExprKind::Field { of, .. } | ExprKind::Widen(of) => first_field(of, item),
        _ => None,
    }
}

impl<'a> Writer<'a> {
    fn path_of(&self, e: &'a Expr, scope: &Scope<'a>) -> Option<Path<'a>> {
        match &e.kind {
            ExprKind::Local(local) => match scope.bound(*local)? {
                Bound::State(slot) => Some((slot, Vec::new())),
                Bound::Given(e, user) | Bound::Held(_, e, user) | Bound::Follows(_, e, user) => self.path_of(e, &user),
                Bound::Part(target, user, _) => self.path_of_target(target, &user),
                _ => match self.lets.get(local).map(|one| one.origin) {
                    Some(Origin::Item(each)) => {
                        let mut path = self.path_of(&each.list, scope)?;
                        path.1.push(None);
                        Some(path)
                    }
                    _ => None,
                },
            },
            ExprKind::Field { of, name, .. } => {
                let mut path = self.path_of(of, scope)?;
                path.1.push(Some(name));
                Some(path)
            }
            ExprKind::Index { of, .. } => {
                let mut path = self.path_of(of, scope)?;
                path.1.push(None);
                Some(path)
            }
            ExprKind::Widen(of) => self.path_of(of, scope),
            _ => None,
        }
    }

    pub(super) fn path_of_target(&self, target: &'a Target, scope: &Scope<'a>) -> Option<Path<'a>> {
        let mut path = match scope.bound(target.local)? {
            Bound::State(slot) => (slot, Vec::new()),
            Bound::Part(target, user, _) => self.path_of_target(target, &user)?,
            _ => return None,
        };
        path.1.extend(target.steps.iter().map(|step| match step {
            Step::Field(name) => Some(name.as_str()),
            Step::Index(_) | Step::Key(_) => None,
        }));
        Some(path)
    }

    fn writes_in(
        &self,
        body: &'a [Statement],
        scope: &Scope<'a>,
        seen: &mut Vec<(usize, usize)>,
        writes: &mut Vec<Path<'a>>,
    ) {
        let this = (body.as_ptr().addr(), scope.component());
        if seen.contains(&this) {
            return;
        }
        seen.push(this);
        for statement in body {
            match statement {
                Statement::Change { target, .. } => writes.extend(self.path_of_target(target, scope)),
                Statement::Await { .. } => return,
                Statement::Emit { event, .. } => {
                    if let Some(heard) = self.heard(*event, scope) {
                        self.writes_in(&heard.action.body, &heard.scope, seen, writes);
                    }
                }
                Statement::Call(Expr { kind: ExprKind::Call { what: Called::Function(id), .. }, .. }) => {
                    if let FunctionBody::Actions(body) = &self.page.function(*id).body {
                        self.writes_in(body, &scope.component_s(), seen, writes);
                    }
                }
                _ => {}
            }
            each_body(statement, &mut |body| self.writes_in(body, scope, seen, writes));
        }
    }

    pub(super) fn rows_that_change_their_key(
        &mut self,
        statement: &'a Statement,
        scope: &mut Scope<'a>,
        flow: Flow,
        ops: &mut Ops,
    ) -> Result<Vec<OwnRow<'a>>> {
        let mut writes = Vec::new();
        let last = match statement {
            Statement::Change { target, .. } | Statement::Await { into: Some(target), .. } => {
                writes.extend(self.path_of_target(target, scope));
                None
            }
            Statement::Emit { event, .. } => {
                let Some(heard) = self.heard(*event, scope) else { return Ok(Vec::new()) };
                self.writes_in(std::slice::from_ref(statement), scope, &mut Vec::new(), &mut writes);
                Some(heard.scope.component())
            }
            _ => return Ok(Vec::new()),
        };
        let (mut changed, mut next) = (Vec::new(), scope.inside.clone());
        while let Some(inside) = next.filter(|_| !writes.is_empty()) {
            let user = inside.user.following(Follows::Names);
            for row in user.rows() {
                let Some(Origin::Item(each)) = self.lets.get(&row.item).map(|one| one.origin) else { continue };
                let Some(list) = self.path_of(&each.list, &user).filter(|_| has_own_key(each)) else { continue };
                let key = each.key.as_ref().and_then(|key| first_field(key, each.item));
                let changes: Vec<Change> = writes.iter().map(|write| change_by(write, &list, key)).collect();
                if changes.contains(&Change::Place) || !changes.contains(&Change::Key) {
                    continue;
                }
                changed.extend(self.own_row(each, &user, scope, flow, ops)?);
            }
            let is_last = last == Some(user.component());
            next = user.inside.clone().filter(|_| !is_last);
        }
        Ok(changed)
    }

    fn own_row(
        &mut self,
        each: &'a For<View>,
        user: &Scope<'a>,
        scope: &mut Scope<'a>,
        flow: Flow,
        ops: &mut Ops,
    ) -> Result<Option<OwnRow<'a>>> {
        let mut user = user.at(scope.count);
        user.touched_as(scope);
        let mut asked = Asked::default();
        self.ask_name(each.item, &user, &mut asked);
        self.refresh(asked, &mut user, flow, ops)?;
        scope.count = user.count;
        let Some(Bound::Local(item)) = user.bound(each.item) else { return Ok(None) };
        let gone = user.gone(each.item).to_vec();
        Ok(Some(OwnRow { each, user, item, gone }))
    }

    pub(super) fn keep_their_new_key(&mut self, rows: Vec<OwnRow<'a>>, count: i32, ops: &mut Ops) -> Result<()> {
        for OwnRow { each, user, item, gone } in rows {
            let mut code = Vec::new();
            self.emit(&each.list, &user.at(count), &mut code)?;
            code.extend([Instr::Local(item + 1), Instr::Index]);
            let expr = self.kept(code);
            self.unless_gone(&gone, vec![ActionOp::SetLocal { index: item, expr }], ops);
        }
        Ok(())
    }
}
