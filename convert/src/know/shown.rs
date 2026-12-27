use loom_compiler::next::syntax::{
    ArgumentValue, BinaryOp, BlockBody, Component, Condition, Declaration, Expr, ExprKind, Member, TypeName, UnaryOp,
    View, ViewCall,
};
use loom_compiler::next::table;

use super::ty::Ty;
use super::{Know, Owner};
use crate::write::keyed::text_of;

type Names = Vec<(String, Ty)>;

struct Shown<'k, 'a> {
    know: &'k mut Know<'a>,
    file: usize,
    owner: Owner,
    names: Names,
}

impl<'a> Know<'a> {
    pub(super) fn show_converted(&mut self) {
        for (file, source) in self.project().sources.iter().enumerate() {
            for declaration in source.converted.iter().flat_map(|tree| &tree.declarations) {
                let Declaration::Component(component) = declaration else { continue };
                let owner = Owner::Component(file, component.name.text.clone());
                let names = self.names_in(file, component);
                let sent = self.sent_by(component);
                self.reaches.entry(owner.clone()).or_default().sends.extend(sent);
                Shown { know: self, file, owner, names }.views(&component.views);
            }
        }
    }

    fn sent_by(&self, component: &Component) -> Vec<String> {
        let events = component.members.iter().filter_map(|member| match member {
            Member::Event(event) => Some(&event.name.text),
            _ => None,
        });
        events.flat_map(|event| self.old_names(event).chain([event.clone()]).collect::<Vec<_>>()).collect()
    }

    fn names_in(&self, file: usize, component: &Component) -> Names {
        let parameters = component.parameters.iter();
        let mut names: Names = parameters.map(|p| (p.name.text.clone(), self.written(file, &p.ty, &[]))).collect();
        for member in &component.members {
            let (name, ty) = match member {
                Member::State(state) => (&state.name, self.typed_or(file, state.ty.as_ref(), &state.first, &names)),
                Member::Let(local) => (&local.name, self.typed_or(file, local.ty.as_ref(), &local.value, &names)),
                _ => continue,
            };
            names.push((name.text.clone(), ty));
        }
        names
    }

    pub(super) fn constant(&self, file: usize, name: &str) -> Ty {
        let tree = self.project().sources[file].converted.iter().flat_map(|tree| &tree.declarations);
        let found = tree.filter_map(|declaration| match declaration {
            Declaration::Constant(constant) if constant.name.text == name => Some(constant),
            _ => None,
        });
        let mut types = found.map(|constant| self.typed_or(file, constant.ty.as_ref(), &constant.value, &Names::new()));
        types.next_back().unwrap_or_default()
    }

    fn typed_or(&self, file: usize, ty: Option<&TypeName>, value: &Expr, names: &Names) -> Ty {
        ty.map_or_else(|| self.told_by(file, value, names), |ty| self.written(file, ty, &[]))
    }

    fn told_by(&self, file: usize, e: &Expr, names: &Names) -> Ty {
        let told = |e: &Expr| self.told_by(file, e, names);
        let all = |items: &mut dyn Iterator<Item = &Expr>| items.fold(Ty::Unknown, |all, e| all.joined(&told(e)));
        match &e.kind {
            ExprKind::Nil => Ty::Nil,
            ExprKind::Bool(_) | ExprKind::Unary(UnaryOp::Not, _) => Ty::Bool,
            ExprKind::Int(_) => Ty::Int,
            ExprKind::Number(_) => Ty::Number,
            ExprKind::Percent(_) => Ty::Percent,
            ExprKind::Pixels(_) => Ty::Px,
            ExprKind::Color(_) => Ty::Color,
            ExprKind::Text(_) | ExprKind::Raw(_) => Ty::Text,
            ExprKind::List(items) => Ty::list(all(&mut items.iter())),
            ExprKind::Dictionary(pairs) => Ty::map(all(&mut pairs.iter().map(|(_, value)| value))),
            ExprKind::Copy { of, .. } | ExprKind::Unary(_, of) => told(of),
            ExprKind::Name(name) => match names.iter().rev().find(|(known, _)| known == name) {
                Some((_, ty)) => ty.clone(),
                None => {
                    let at = self.project().state(file, name).map(|(at, _)| at);
                    at.map_or(Ty::Unknown, |at| self.constant(at, name))
                }
            },
            ExprKind::Member { of, name, .. } => match &of.kind {
                ExprKind::Name(ty) if self.exact_type(file, ty).is_some() => {
                    self.exact_type(file, ty).map_or(Ty::Unknown, Ty::Declared)
                }
                _ => self.field(&told(of), &name.text),
            },
            ExprKind::Call { of, .. } => match &of.kind {
                ExprKind::Name(name) => match (self.exact_type(file, name), table::shape(name)) {
                    (Some(id), _) => Ty::Declared(id),
                    (_, Some(shape)) => Ty::BuiltIn(shape.name),
                    _ => {
                        let function = self.project().converted_function(file, name);
                        function.map_or(Ty::Unknown, |(at, f)| self.result_of(at, f, &Default::default()))
                    }
                },
                _ => told(of),
            },
            ExprKind::Binary(BinaryOp::Coalesce, a, b) => told(a).plain().joined(&told(b)),
            ExprKind::Binary(BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Mod, a, b) => {
                told(a).joined(&told(b))
            }
            ExprKind::Binary(BinaryOp::Div, ..) => Ty::Number,
            ExprKind::Binary(..) => Ty::Bool,
            ExprKind::Choose { then, otherwise, .. } => told(then).joined(&told(otherwise)),
            _ => Ty::Unknown,
        }
    }
}

impl Shown<'_, '_> {
    fn views(&mut self, views: &[View]) {
        let depth = self.names.len();
        for view in views {
            self.view(view);
        }
        self.names.truncate(depth);
    }

    fn told(&self, e: &Expr) -> Ty {
        self.know.told_by(self.file, e, &self.names)
    }

    fn view(&mut self, view: &View) {
        match view {
            View::Call(call) => self.call(call),
            View::If(it) => {
                let depth = self.names.len();
                for condition in &it.conditions {
                    if let Condition::Has { name, value } = condition {
                        let same = Expr { kind: ExprKind::Name(name.text.clone()), place: name.place };
                        let ty = self.told(value.as_ref().unwrap_or(&same)).plain().clone();
                        self.names.push((name.text.clone(), ty));
                    }
                }
                self.views(&it.then);
                self.names.truncate(depth);
                it.otherwise.iter().for_each(|other| self.views(&other.body));
            }
            View::For(it) => {
                let depth = self.names.len();
                let of = self.told(&it.list);
                let item = if of.is_numeric() { Ty::Int } else { of.element() };
                self.names.push((it.item.text.clone(), item));
                self.names.extend(it.index.iter().map(|index| (index.text.clone(), Ty::Int)));
                self.views(&it.body);
                self.names.truncate(depth);
            }
            View::Switch(it) => {
                it.cases.iter().for_each(|case| self.views(&case.body));
                it.otherwise.iter().for_each(|other| self.views(&other.body));
            }
            View::Let(local) => {
                let ty = self.know.typed_or(self.file, local.ty.as_ref(), &local.value, &self.names);
                self.names.push((local.name.text.clone(), ty));
            }
            View::Slot(slot) => {
                let given = slot.arguments.iter().map(|argument| match &argument.value {
                    ArgumentValue::Value(e) => (String::new(), self.told(e)),
                    ArgumentValue::Binding(_) => (String::new(), Ty::Unknown),
                });
                let given = given.collect();
                if let Owner::Component(file, name) = self.owner.clone() {
                    self.know.fills.insert((file, name, slot.name.text.clone()), given);
                }
                slot.block.iter().for_each(|block| self.body(&block.body));
            }
            View::Fill(fill) => self.body(&fill.block.body),
            View::Content(_) => {}
        }
    }

    fn body(&mut self, body: &BlockBody) {
        if let BlockBody::Views(views) = body {
            self.views(views);
        }
    }

    fn call(&mut self, call: &ViewCall) {
        let ids = call.modifiers.iter().filter(|modifier| modifier.name.text == "id");
        let ids = ids.filter_map(|modifier| match &modifier.arguments.first()?.value {
            ArgumentValue::Value(e) => text_of(e),
            ArgumentValue::Binding(_) => None,
        });
        for id in ids {
            self.know.has_id(self.file, id, call.name.text == "ScrollView");
        }
        let project = self.know.project();
        let at = match &call.library {
            Some(alias) => project.alias(self.file, &alias.text),
            None => Some(self.file),
        };
        let name = call.name.text.as_str();
        let found = at.and_then(|at| {
            let old = project.component(at, name).map(|(at, _)| at);
            old.or_else(|| project.converted_component(at, name).map(|(at, _)| at))
        });
        if let Some(at) = found {
            let reach = self.know.reaches.entry(self.owner.clone()).or_default();
            reach.calls.insert(Owner::Component(at, name.into()));
        }
        call.block.iter().for_each(|block| self.body(&block.body));
        for modifier in &call.modifiers {
            modifier.block.iter().for_each(|block| self.body(&block.body));
        }
    }
}
