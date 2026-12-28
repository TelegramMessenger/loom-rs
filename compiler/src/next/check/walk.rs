use super::super::checked::*;

pub enum Id<'m> {
    Local(&'m mut LocalId),
    Named(&'m mut LocalId),
    Type(&'m mut TypeId),
    Constant(&'m mut ConstantId),
    Function(&'m mut FunctionId),
    Component(&'m mut ComponentId),
    Extern(&'m mut ExternId),
    Event(&'m mut EventId),
    Environment(&'m mut EnvironmentName),
    AppText(&'m Expr),
    Sets(&'m mut EnvironmentName),
    Awaited(&'m mut Awaited),
    Inside(&'m mut Expr),
    OfView(&'m Expr),
    RowsOf(LocalId, Option<&'m Expr>),
    Outside,
}

pub struct Walk<'w>(pub &'w mut dyn FnMut(Id));

impl Walk<'_> {
    fn local(&mut self, id: &mut LocalId) {
        (self.0)(Id::Local(id));
    }

    fn named(&mut self, id: &mut LocalId) {
        (self.0)(Id::Named(id));
    }

    pub fn ty(&mut self, ty: &mut Type) {
        match ty {
            Type::Declared(id) => (self.0)(Id::Type(id)),
            Type::List(of) | Type::Dictionary(of) | Type::Optional(of) | Type::BuiltInOf(_, of) => self.ty(of),
            Type::Function(from, to) => {
                from.iter_mut().for_each(|ty| self.ty(ty));
                self.ty(to);
            }
            _ => {}
        }
    }

    pub fn expr(&mut self, e: &mut Expr) {
        (self.0)(Id::Inside(e));
        self.inside(e);
        (self.0)(Id::Outside);
    }

    fn inside(&mut self, e: &mut Expr) {
        self.ty(&mut e.ty);
        if let ExprKind::Call { what: Called::BuiltIn { name: "l10n", .. }, .. } = &e.kind {
            (self.0)(Id::AppText(e));
        }
        match &mut e.kind {
            ExprKind::Local(id) => self.local(id),
            ExprKind::Constant(id) => (self.0)(Id::Constant(id)),
            ExprKind::Environment(name) => (self.0)(Id::Environment(name)),
            ExprKind::Join(all) | ExprKind::List(all) | ExprKind::Record(all) => self.exprs(all),
            ExprKind::Field { of, .. } | ExprKind::Widen(of) | ExprKind::Unary(_, of) => self.expr(of),
            ExprKind::Index { of, at } | ExprKind::Key { of, at } | ExprKind::Binary(_, of, at) => {
                self.expr(of);
                self.expr(at);
            }
            ExprKind::Choose { condition, then, otherwise } => {
                self.expr(condition);
                self.expr(then);
                self.expr(otherwise);
            }
            ExprKind::Case { holds: Some(holds), .. } => self.expr(holds),
            ExprKind::Dictionary(_)
            | ExprKind::Copy { .. }
            | ExprKind::Make { .. }
            | ExprKind::Switch(_)
            | ExprKind::Lambda { .. }
            | ExprKind::Call { .. } => self.larger(&mut e.kind),
            _ => {}
        }
    }

    fn larger(&mut self, kind: &mut ExprKind) {
        match kind {
            ExprKind::Dictionary(items) => {
                for (key, value) in items {
                    self.expr(key);
                    self.expr(value);
                }
            }
            ExprKind::Copy { of, changes } => {
                self.expr(of);
                changes.iter_mut().for_each(|(_, value)| self.expr(value));
            }
            ExprKind::Make { given, .. } => self.given(given),
            ExprKind::Switch(switch) => self.switch(switch, |walk, body| walk.expr(body)),
            ExprKind::Lambda { names, body } => {
                names.iter_mut().for_each(|id| self.named(id));
                self.expr(body);
            }
            ExprKind::Call { what, given } => {
                match what {
                    Called::Function(id) => (self.0)(Id::Function(id)),
                    Called::Extern(id) => (self.0)(Id::Extern(id)),
                    Called::Local(id) => self.local(id),
                    Called::BuiltIn { .. } => {}
                }
                self.some(given);
            }
            _ => {}
        }
    }

    pub fn exprs(&mut self, all: &mut [Expr]) {
        all.iter_mut().for_each(|e| self.expr(e));
    }

    fn some(&mut self, all: &mut [Option<Expr>]) {
        all.iter_mut().flatten().for_each(|e| self.expr(e));
    }

    pub fn value(&mut self, value: &mut Value) {
        match value {
            Value::Expr(e) => self.expr(e),
            Value::Binding(target) => self.target(target),
        }
    }

    pub fn given(&mut self, given: &mut [Given]) {
        given.iter_mut().for_each(|given| self.value(&mut given.value));
    }

    fn target(&mut self, target: &mut Target) {
        self.local(&mut target.local);
        for step in &mut target.steps {
            if let Step::Index(at) | Step::Key(at) = step {
                self.expr(at);
            }
        }
    }

    pub fn one_let(&mut self, one: &mut Let) {
        self.local(&mut one.local);
        self.expr(&mut one.value);
    }

    fn switch<B>(&mut self, switch: &mut Switch<B>, mut body: impl FnMut(&mut Self, &mut B)) {
        self.expr(&mut switch.value);
        for case in &mut switch.cases {
            case.patterns.iter_mut().filter_map(|pattern| pattern.holds.as_mut()).for_each(|id| self.named(id));
            body(self, &mut case.body);
        }
        switch.otherwise.iter_mut().for_each(|otherwise| body(self, otherwise));
    }

    fn branch<T>(&mut self, branch: &mut If<T>, mut body: impl FnMut(&mut Self, &mut [T])) {
        for condition in &mut branch.conditions {
            match condition {
                Condition::Is(e) => self.expr(e),
                Condition::Has(one) => self.one_let(one),
            }
        }
        body(self, &mut branch.then);
        body(self, &mut branch.otherwise);
    }

    fn each<T>(&mut self, each: &mut For<T>, body: impl FnOnce(&mut Self, &mut [T])) {
        self.local(&mut each.item);
        each.index.iter_mut().for_each(|id| self.local(id));
        self.expr(&mut each.list);
        each.key.iter_mut().for_each(|key| self.expr(key));
        body(self, &mut each.body);
    }

    fn action(&mut self, action: &mut Action) {
        action.names.iter_mut().for_each(|id| self.local(id));
        self.statements(&mut action.body);
    }

    fn block(&mut self, block: &mut Block) {
        block.names.iter_mut().for_each(|id| self.local(id));
        self.views(&mut block.views);
    }

    pub fn views(&mut self, views: &mut [View]) {
        views.iter_mut().for_each(|view| self.view(view));
    }

    fn view(&mut self, view: &mut View) {
        match view {
            View::BuiltIn(view) => {
                self.given(&mut view.given);
                view.block.iter_mut().for_each(|block| self.block(block));
                self.modifiers(&mut view.modifiers);
            }
            View::Component(used) => self.used(used),
            View::If(branch) => self.branch(branch, |walk, views| walk.views(views)),
            View::For { each, on_move } => {
                (self.0)(Id::RowsOf(each.item, each.key.as_ref()));
                self.each(each, |walk, views| walk.views(views));
                on_move.iter_mut().for_each(|action| self.action(action));
            }
            View::Switch(switch) => self.switch(switch, |walk, views| walk.views(views)),
            View::Let(one) => self.one_let(one),
            View::Slot { given, otherwise, .. } => {
                self.exprs(given);
                self.views(otherwise);
            }
            View::Content(_) => {}
        }
    }

    fn used(&mut self, used: &mut Use) {
        (self.0)(Id::Component(&mut used.component));
        used.given.iter_mut().flatten().for_each(|value| self.value(value));
        self.views(&mut used.content);
        used.slots.iter_mut().flatten().for_each(|block| self.block(block));
        self.modifiers(&mut used.modifiers);
        for heard in &mut used.heard {
            (self.0)(Id::Event(&mut heard.event));
            self.action(&mut heard.action);
        }
    }

    pub fn modifiers(&mut self, modifiers: &mut [Modifier]) {
        for modifier in modifiers {
            match modifier {
                Modifier::BuiltIn { name, given, block, .. } => {
                    if let ("id", [Given { value: Value::Expr(id), .. }]) = (*name, given.as_slice()) {
                        (self.0)(Id::OfView(id));
                    }
                    self.given(given);
                    block.iter_mut().for_each(|block| self.block(block));
                }
                Modifier::On { given, action, .. } => {
                    self.given(given);
                    self.action(action);
                }
                Modifier::Extern { modifier, given, .. } => {
                    (self.0)(Id::Extern(modifier));
                    self.some(given);
                }
                Modifier::Environment { values, .. } => {
                    for (name, value) in values {
                        (self.0)(Id::Sets(name));
                        self.expr(value);
                    }
                }
            }
        }
    }

    pub fn statements(&mut self, statements: &mut [Statement]) {
        statements.iter_mut().for_each(|statement| self.statement(statement));
    }

    fn statement(&mut self, statement: &mut Statement) {
        match statement {
            Statement::Let(one) => self.one_let(one),
            Statement::Change { target, how, .. } => {
                self.target(target);
                match how {
                    Change::Set(e) | Change::Append(e) | Change::Remove { at: e } => self.expr(e),
                    Change::Insert { value: a, at: b } | Change::Move { from: a, before: b } => {
                        self.expr(a);
                        self.expr(b);
                    }
                }
            }
            Statement::Call(call) => self.expr(call),
            Statement::Emit { event, given, .. } => {
                (self.0)(Id::Event(event));
                self.exprs(given);
            }
            Statement::Animate { curve, body, .. } => {
                self.expr(curve);
                self.statements(body);
            }
            Statement::Timer { seconds, body, into, .. } => {
                into.iter_mut().for_each(|target| self.target(target));
                self.expr(seconds);
                self.statements(body);
            }
            Statement::Await { what, timeout, into, .. } => {
                into.iter_mut().for_each(|target| self.target(target));
                timeout.iter_mut().for_each(|seconds| self.expr(seconds));
                self.awaited(what);
            }
            Statement::If(branch) => self.branch(branch, |walk, body| walk.statements(body)),
            Statement::For(each) => self.each(each, |walk, body| walk.statements(body)),
            Statement::Switch(switch) => self.switch(switch, |walk, body| walk.statements(body)),
            Statement::Try { body, error, catch, .. } => {
                self.statements(body);
                error.iter_mut().for_each(|id| self.local(id));
                self.statements(catch);
            }
            Statement::Return { value, .. } => value.iter_mut().for_each(|value| self.expr(value)),
        }
    }

    fn awaited(&mut self, what: &mut Awaited) {
        (self.0)(Id::Awaited(what));
        match what {
            Awaited::Extern { function, given } => {
                (self.0)(Id::Extern(function));
                self.some(given);
            }
            Awaited::Function { function, given } => {
                (self.0)(Id::Function(function));
                self.some(given);
            }
            Awaited::Sleep(seconds) => self.expr(seconds),
            Awaited::All(all) | Awaited::Race(all) => all.iter_mut().for_each(|one| self.awaited(one)),
        }
    }

    pub fn declared(&mut self, declared: &mut Declared) {
        match &mut declared.shape {
            Shape::Record(fields) => {
                for field in fields {
                    self.ty(&mut field.ty);
                    field.default.iter_mut().for_each(|e| self.expr(e));
                }
            }
            Shape::Enum(cases) => cases.iter_mut().filter_map(|case| case.holds.as_mut()).for_each(|ty| self.ty(ty)),
        }
    }

    pub fn environment(&mut self, environment: &mut Environment) {
        self.ty(&mut environment.ty);
        self.expr(&mut environment.default);
    }

    pub fn external(&mut self, external: &mut Extern) {
        for parameter in &mut external.parameters {
            self.ty(&mut parameter.ty);
            parameter.default.iter_mut().for_each(|e| self.expr(e));
        }
        external.result.iter_mut().for_each(|ty| self.ty(ty));
    }

    pub fn event(&mut self, event: &mut Event) {
        event.parameters.iter_mut().for_each(|(_, ty)| self.ty(ty));
    }

    pub fn function(&mut self, function: &mut Function) {
        function.of.iter_mut().for_each(|id| (self.0)(Id::Component(id)));
        self.parameters(&mut function.parameters);
        self.ty(&mut function.result);
        match &mut function.body {
            FunctionBody::Value { lets, result } => {
                lets.iter_mut().for_each(|one| self.one_let(one));
                self.expr(result);
            }
            FunctionBody::Actions(statements) => self.statements(statements),
        }
    }

    fn parameters(&mut self, parameters: &mut [Parameter]) {
        parameters.iter_mut().for_each(|parameter| self.local(&mut parameter.local));
        parameters.iter_mut().filter_map(|parameter| parameter.default.as_mut()).for_each(|e| self.expr(e));
    }

    pub fn component(&mut self, component: &mut Component) {
        self.parameters(&mut component.parameters);
        component.events.iter_mut().chain(&mut component.sends).for_each(|id| (self.0)(Id::Event(id)));
        component.slots.iter_mut().flat_map(|slot| &mut slot.gives).for_each(|ty| self.ty(ty));
        component.states.iter_mut().for_each(|state| self.local(&mut state.local));
        component.states.iter_mut().for_each(|state| self.expr(&mut state.first));
        component.lets.iter_mut().for_each(|one| self.one_let(one));
        component.states.iter_mut().filter_map(|state| state.source.as_mut()).for_each(|e| self.expr(e));
        for handler in &mut component.handlers {
            let Hears::Source(id) = &mut handler.hears;
            self.local(id);
            self.action(&mut handler.action);
        }
        self.views(&mut component.views);
    }
}
