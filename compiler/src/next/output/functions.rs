use std::collections::{HashMap, HashSet};

use super::actions::each_value;
use super::checked::{
    Awaited, Called, ConstantId, Expr, ExprKind, Function, FunctionBody, FunctionId, LocalId, Page, Statement, Target,
};
use super::measure::each_part;

pub(super) struct Kinds {
    splits: Vec<bool>,
    repeats: Vec<bool>,
    is_deep: Vec<bool>,
    reads: Vec<Vec<LocalId>>,
}

#[derive(Clone, Default)]
pub(super) struct Found {
    calls: Vec<usize>,
    constants: Vec<ConstantId>,
    pub reads: Vec<LocalId>,
}

impl Kinds {
    pub fn of(page: &Page) -> Kinds {
        let count = page.functions.len();
        let mut kinds = Kinds {
            splits: vec![false; count],
            repeats: vec![false; count],
            is_deep: vec![false; count],
            reads: vec![Vec::new(); count],
        };
        loop {
            let splits = |function: &Function| match &function.body {
                FunctionBody::Actions(body) => kinds.splits(body),
                FunctionBody::Value { .. } => false,
            };
            let splits: Vec<bool> = page.functions.iter().map(splits).collect();
            if splits == kinds.splits {
                break;
            }
            kinds.splits = splits;
        }
        let found: Vec<Found> = page.functions.iter().map(Found::in_function).collect();
        for (from, (repeats, reads)) in kinds.repeats.iter_mut().zip(&mut kinds.reads).enumerate() {
            let mut seen = vec![false; count];
            let mut next = found[from].calls.clone();
            reads.extend(&found[from].reads);
            while let Some(function) = next.pop() {
                if !std::mem::replace(&mut seen[function], true) {
                    next.extend(&found[function].calls);
                    reads.extend(&found[function].reads);
                }
            }
            *repeats = seen[from];
            reads.sort_unstable();
            reads.dedup();
        }
        kinds.find_deep(page, found);
        kinds
    }

    fn find_deep(&mut self, page: &Page, mut found: Vec<Found>) {
        let lets = page.components.iter().flat_map(|component| &component.lets);
        let lets: HashMap<LocalId, Found> = lets.map(|one| (one.local, Found::in_value(&one.value))).collect();
        let constants: Vec<Found> = page.constants.iter().map(|one| Found::in_value(&one.value)).collect();
        for found in &mut found {
            let (mut seen, mut known) = (HashSet::new(), HashSet::new());
            loop {
                let inside = if let Some(read) = found.reads.pop() {
                    lets.get(&read).filter(|_| seen.insert(read))
                } else if let Some(constant) = found.constants.pop() {
                    known.insert(constant.0).then_some(&constants[constant.0 as usize])
                } else {
                    break;
                };
                if let Some(inside) = inside {
                    found.calls.extend(&inside.calls);
                    found.constants.extend(&inside.constants);
                    found.reads.extend(&inside.reads);
                }
            }
        }
        let mut next: Vec<usize> = (0..found.len()).filter(|&function| self.repeats[function]).collect();
        while let Some(function) = next.pop() {
            if !std::mem::replace(&mut self.is_deep[function], true) {
                next.extend(&found[function].calls);
            }
        }
    }

    pub fn is_deep(&self, function: FunctionId) -> bool {
        self.is_deep[function.0 as usize]
    }

    pub fn repeats(&self, function: FunctionId) -> bool {
        self.repeats[function.0 as usize]
    }

    pub fn reads(&self, function: FunctionId) -> &[LocalId] {
        &self.reads[function.0 as usize]
    }

    pub fn all_reads(&self, found: &Found) -> Vec<LocalId> {
        let called = found.calls.iter().flat_map(|&function| &self.reads[function]);
        found.reads.iter().chain(called).copied().collect()
    }

    pub fn calls_that_read(&self, found: &Found, local: LocalId) -> usize {
        found.calls.iter().filter(|&&function| self.reads[function].contains(&local)).count()
    }

    pub fn splits(&self, body: &[Statement]) -> bool {
        body.iter().any(|statement| match statement {
            Statement::Await { .. } | Statement::For(_) | Statement::Try { .. } | Statement::Return { .. } => true,
            Statement::Call(Expr { kind: ExprKind::Call { what: Called::Function(id), .. }, .. }) => {
                self.splits[id.0 as usize]
            }
            Statement::Animate { body, .. } | Statement::Timer { body, .. } => self.splits(body),
            Statement::If(branch) => self.splits(&branch.then) || self.splits(&branch.otherwise),
            Statement::Switch(switch) => {
                switch.cases.iter().map(|case| &case.body).chain(&switch.otherwise).any(|body| self.splits(body))
            }
            Statement::Let(_) | Statement::Change { .. } | Statement::Call(_) | Statement::Emit { .. } => false,
        })
    }
}

impl Found {
    pub fn in_function(function: &Function) -> Found {
        let mut found = Found::default();
        function.parameters.iter().filter_map(|one| one.default.as_ref()).for_each(|default| found.add(default));
        match &function.body {
            FunctionBody::Value { lets, result } => {
                lets.iter().map(|one| &one.value).chain([result]).for_each(|value| found.add(value));
            }
            FunctionBody::Actions(body) => found.add_all(body),
        }
        found
    }

    pub fn in_value(e: &Expr) -> Found {
        let mut found = Found::default();
        found.add(e);
        found
    }

    pub fn in_body(body: &[Statement]) -> Found {
        let mut found = Found::default();
        found.add_all(body);
        found
    }

    pub fn add(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Call { what: Called::Function(id), .. } => self.calls.push(id.0 as usize),
            ExprKind::Constant(id) => self.constants.push(*id),
            ExprKind::Local(local) | ExprKind::Call { what: Called::Local(local), .. } => self.reads.push(*local),
            _ => {}
        }
        each_part(e, &mut |part| self.add(part));
    }

    fn into(&mut self, into: &Option<Target>) {
        self.reads.extend(into.iter().map(|into| into.local));
    }

    fn add_all(&mut self, body: &[Statement]) {
        for statement in body {
            each_value(statement, &mut |value| self.add(value));
            match statement {
                Statement::Change { target, .. } => self.reads.push(target.local),
                Statement::Await { what, into, .. } => {
                    self.into(into);
                    if let Awaited::Function { function, .. } = what {
                        self.calls.push(function.0 as usize);
                    }
                }
                Statement::Timer { body, into, .. } => {
                    self.into(into);
                    self.add_all(body);
                }
                Statement::Animate { body, .. } => self.add_all(body),
                Statement::If(branch) => {
                    self.add_all(&branch.then);
                    self.add_all(&branch.otherwise);
                }
                Statement::Switch(switch) => {
                    let bodies = switch.cases.iter().map(|case| &case.body).chain(&switch.otherwise);
                    bodies.for_each(|body| self.add_all(body));
                }
                Statement::For(each) => self.add_all(&each.body),
                Statement::Try { body, catch, .. } => {
                    self.add_all(body);
                    self.add_all(catch);
                }
                Statement::Let(_) | Statement::Call(_) | Statement::Emit { .. } | Statement::Return { .. } => {}
            }
        }
    }
}
