use super::{LoadError, MAX_DEPTH, Result};
use crate::{ActionOp, AwaitSite, Document, FirstOf, Instr, NodeKind, Overlap, Prop, PropKey, PropValue, TimerTarget};

struct Reach<'a> {
    document: &'a Document,
    component: Option<usize>,
    count: usize,
    round: u32,
    exprs: Vec<u32>,
    actions: Vec<u32>,
    waiting: Vec<i32>,
    acting: Vec<i32>,
    stack: Vec<(i32, usize)>,
    depths: Vec<usize>,
}

fn fail<T>(message: &str, at: usize) -> Result<T> {
    Err(LoadError { message: message.into(), offset: at })
}

fn binds(prop: &Prop) -> bool {
    let is_target = prop.key == PropKey::Binding || prop.key.is_slot_target();
    is_target || matches!(prop.key, PropKey::LoadMore | PropKey::OnMove | PropKey::MoveKeys)
}

pub(super) fn check(document: &Document) -> Result<()> {
    let components = document.components();
    let mut reach = Reach::of(document);
    for (n, component) in components.iter().enumerate() {
        let root = &document.nodes[component.root as usize];
        if root.kind == NodeKind::Component || root.kind.is_transparent() && root.kind != NodeKind::Group {
            return fail("a component without a view of its own", n);
        }
        reach.enters(Some(n), component.count());
        reach.tree(component.root)?;
        reach.waiting.extend(component.values.iter().filter_map(|one| match one.first {
            FirstOf::Expr(expr) => Some(expr),
            FirstOf::Constant(_) => None,
        }));
        reach.follow()?;
    }
    reach.enters(None, document.state.len());
    reach.tree(document.root)?;
    reach.acting.extend(document.handlers.iter().map(|handler| handler.action));
    reach.waiting.extend(document.sources.iter().flat_map(|source| &source.args));
    if let Some(extra) = &document.extra {
        reach.waiting.extend(extra.first.iter().map(|first| first.expr));
        reach.acting.extend(extra.changes.iter().map(|change| change.action));
    }
    reach.follow()
}

impl<'a> Reach<'a> {
    fn of(document: &'a Document) -> Reach<'a> {
        Reach {
            document,
            component: None,
            count: 0,
            round: 0,
            exprs: vec![0; document.exprs.len()],
            actions: vec![0; document.actions.len()],
            waiting: Vec::with_capacity(document.exprs.len()),
            acting: Vec::with_capacity(document.actions.len()),
            stack: Vec::with_capacity(MAX_DEPTH),
            depths: Vec::with_capacity(document.components().len() + 1),
        }
    }

    fn enters(&mut self, component: Option<usize>, count: usize) {
        (self.component, self.count) = (component, count);
        self.round += 1;
    }

    fn tree(&mut self, root: i32) -> Result<()> {
        let mut deepest = 0;
        self.stack.push((root, 1));
        while let Some((n, depth)) = self.stack.pop() {
            let node = &self.document.nodes[n as usize];
            self.stack.extend(node.children.iter().map(|&child| (child, depth + 1)));
            let used = if node.kind == NodeKind::Component { Some(self.used(n as usize)?) } else { None };
            if let Some(component) = self.component
                && (matches!(node.kind, NodeKind::List | NodeKind::Hlist) || used.is_some_and(|used| used >= component))
            {
                return fail("a component can't hold this view", n as usize);
            }
            deepest = deepest.max(depth - 1 + used.map_or(1, |used| self.depths[used]));
            for prop in &node.props {
                if self.component.is_some() && binds(prop) {
                    return fail("a component can't bind this", n as usize);
                }
                match &prop.value {
                    PropValue::Constant(_) => {}
                    PropValue::Expr(expr) => self.waiting.push(*expr),
                    PropValue::Binding(slot) => self.slot(*slot)?,
                    PropValue::Action(action) => self.acting.push(*action),
                }
            }
        }
        if deepest > MAX_DEPTH + 1 {
            return fail("the tree is too deep", root as usize);
        }
        self.depths.push(deepest);
        Ok(())
    }

    fn used(&self, n: usize) -> Result<usize> {
        let node = &self.document.nodes[n];
        let given = node.props.iter().filter(|p| matches!(p.value, PropValue::Expr(_))).count();
        let is_whole = |&used: &usize| {
            let component = self.document.components().get(used);
            component.is_some_and(|component| component.given.len() == given)
        };
        let used = node.component().filter(is_whole);
        match used.filter(|_| node.props.len() == given + 1 && node.children.is_empty()) {
            Some(used) => Ok(used),
            None => fail("bad use of a component", n),
        }
    }

    fn slot(&self, slot: i32) -> Result<()> {
        if (slot as usize) < self.count { Ok(()) } else { fail("a state that isn't there", slot as usize) }
    }

    fn follow(&mut self) -> Result<()> {
        while let Some(action) = self.acting.pop() {
            if std::mem::replace(&mut self.actions[action as usize], self.round) == self.round {
                continue;
            }
            let action = &self.document.actions[action as usize];
            if self.component.is_some() && action.overlap != Overlap::Together {
                return fail("a component can't wait", 0);
            }
            self.ops(&action.ops)?;
        }
        while let Some(expr) = self.waiting.pop() {
            if std::mem::replace(&mut self.exprs[expr as usize], self.round) == self.round {
                continue;
            }
            let found = &self.document.exprs[expr as usize];
            for &slot in found.deps() {
                self.slot(slot as i32)?;
            }
            if found.is_flat() {
                continue;
            }
            for instr in &found.code {
                match *instr {
                    Instr::PageSlot(slot) if self.component.is_none() => {
                        return fail("the page reads its own state from outside", slot as usize);
                    }
                    Instr::Lifted(..) if self.component.is_some() => {
                        return fail("a component can't be lifted", expr as usize);
                    }
                    Instr::Apply(body, _) | Instr::Each(_, body, _) => self.waiting.push(body),
                    _ => {}
                }
            }
        }
        Ok(())
    }

    fn waits(&self) -> Result<()> {
        if self.component.is_none() { Ok(()) } else { fail("a component can't wait", 0) }
    }

    fn site(&mut self, site: &AwaitSite) -> Result<()> {
        self.waits()?;
        self.waiting.extend(Some(site.timeout).filter(|&expr| expr >= 0));
        self.acting.extend([site.resume, site.on_error].into_iter().filter(|&action| action >= 0));
        Ok(())
    }

    fn ops(&mut self, ops: &[ActionOp]) -> Result<()> {
        for op in ops {
            match op {
                ActionOp::Set { slot, expr } | ActionOp::Append { slot, expr } => {
                    self.slot(*slot)?;
                    self.waiting.push(*expr);
                }
                ActionOp::Remove { slot, index } => {
                    self.slot(*slot)?;
                    self.waiting.push(*index);
                }
                ActionOp::Toggle { slot } => self.slot(*slot)?,
                ActionOp::SetField { slot, index, expr, .. } | ActionOp::SetIndex { slot, index, expr } => {
                    self.slot(*slot)?;
                    self.waiting.extend([*index, *expr]);
                }
                ActionOp::Emit { args, .. } | ActionOp::Host { args, .. } => self.waiting.extend(args),
                ActionOp::Bind { expr } | ActionOp::SetLocal { expr, .. } => self.waiting.push(*expr),
                ActionOp::CancelTimer { expr } => {
                    self.waits()?;
                    self.waiting.push(*expr);
                }
                ActionOp::Animate { curve, ops, .. } => {
                    self.waiting.extend(curve);
                    self.ops(ops)?;
                }
                ActionOp::IfElse { cond, then, otherwise } => {
                    self.waiting.push(*cond);
                    self.ops(then)?;
                    self.ops(otherwise)?;
                }
                ActionOp::Timer { key, delay, target, ops, .. } => {
                    self.waits()?;
                    self.waiting.extend(key.iter().chain([delay]));
                    if let TimerTarget::State(slot) = target {
                        self.slot(*slot)?;
                    }
                    self.ops(ops)?;
                }
                ActionOp::AwaitHost { args, site, .. } => {
                    self.waiting.extend(args);
                    self.site(site)?;
                }
                ActionOp::AwaitGroup { branches, site, .. } => {
                    self.waiting.extend(branches.iter().flat_map(|branch| &branch.args));
                    self.site(site)?;
                }
                ActionOp::Jump { action } => self.acting.push(*action),
            }
        }
        Ok(())
    }
}
