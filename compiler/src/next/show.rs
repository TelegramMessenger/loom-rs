use std::fmt::Write;

use super::checked::*;

pub fn page(page: &Page) -> String {
    let mut show = Show { page, slots: &[], out: String::new(), depth: 0 };
    show.page();
    show.out
}

struct Show<'a> {
    page: &'a Page,
    slots: &'a [Slot],
    out: String,
    depth: usize,
}

impl<'a> Show<'a> {
    fn line(&mut self, text: &str) {
        for _ in 0..self.depth {
            self.out.push_str("    ");
        }
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn inside(&mut self, write: impl FnOnce(&mut Self)) {
        self.depth += 1;
        write(self);
        self.depth -= 1;
    }

    fn page(&mut self) {
        let page = self.page;
        self.line(&format!("page {}", page.component(page.opened).name));
        for declared in &page.types {
            match &declared.shape {
                Shape::Record(fields) => {
                    self.line(&format!("type {}", declared.name));
                    self.inside(|s| {
                        for field in fields {
                            let default = field.default.as_ref().map(|d| format!(" = {}", s.expr(d)));
                            let ty = page.written(&field.ty);
                            s.line(&format!("{}: {ty}{}", field.name, default.unwrap_or_default()));
                        }
                    });
                }
                Shape::Enum(cases) => {
                    self.line(&format!("enum {}", declared.name));
                    self.inside(|s| {
                        for case in cases {
                            let holds = case.holds.as_ref().map(|ty| format!("({})", page.written(ty)));
                            s.line(&format!("{}{}", case.name, holds.unwrap_or_default()));
                        }
                    });
                }
            }
        }
        for constant in &page.constants {
            let value = self.typed(&constant.value);
            self.line(&format!("constant {} = {value}", constant.name));
        }
        for one in &page.environments {
            let default = self.expr(&one.default);
            self.line(&format!("environment {}: {} = {default}", one.name, page.written(&one.ty)));
        }
        for external in &page.externs {
            let parameters: Vec<String> = external
                .parameters
                .iter()
                .map(|p| {
                    let default = p.default.as_ref().map(|d| format!(" = {}", self.expr(d)));
                    format!("{}: {}{}", p.name, page.written(&p.ty), default.unwrap_or_default())
                })
                .collect();
            let result = external.result.as_ref().map(|ty| format!(" -> {}", page.written(ty)));
            self.line(&format!(
                "extern {} {}({}){}",
                external.kind.word(),
                external.path(),
                parameters.join(", "),
                result.unwrap_or_default()
            ));
        }
        for event in &page.events {
            let parameters: Vec<String> =
                event.parameters.iter().map(|(name, ty)| format!("{name}: {}", page.written(ty))).collect();
            self.line(&format!("event {}({})", event.name, parameters.join(", ")));
        }
        for function in &page.functions {
            let parameters = self.parameters(&function.parameters);
            let public = if function.is_public { "public " } else { "" };
            let waits = if function.waits { "async " } else { "" };
            let name = self.function(function);
            self.line(&format!("{public}{waits}func {name}({parameters}) -> {}", page.written(&function.result)));
            self.inside(|s| match &function.body {
                FunctionBody::Value { lets, result } => {
                    s.lets(lets);
                    let result = s.expr(result);
                    s.line(&format!("return {result}"));
                }
                FunctionBody::Actions(statements) => s.statements(statements),
            });
        }
        for component in &page.components {
            self.component(component);
        }
    }

    fn component(&mut self, component: &'a Component) {
        self.slots = &component.slots;
        let parameters = self.parameters(&component.parameters);
        self.line(&format!("component {}({parameters})", component.name));
        self.inside(|s| {
            for (word, events) in [("declares", &component.events), ("sends", &component.sends)] {
                if !events.is_empty() {
                    let events: Vec<&str> = events.iter().map(|id| s.page.event(*id).name.as_str()).collect();
                    s.line(&format!("{word} {}", events.join(", ")));
                }
            }
            for slot in &component.slots {
                let gives: Vec<String> = slot.gives.iter().map(|ty| s.page.written(ty)).collect();
                let needed = if slot.needed { " needed" } else { "" };
                s.line(&format!("slot {}({}){needed}", slot.name, gives.join(", ")));
            }
            for state in &component.states {
                let source = state.source.as_ref().map(|source| format!(" from {}", s.expr(source)));
                let first = s.expr(&state.first);
                let local = s.declared(state.local);
                s.line(&format!("state {local} = {first}{}", source.unwrap_or_default()));
            }
            s.lets(&component.lets);
            for handler in &component.handlers {
                let Hears::Source(local) = handler.hears;
                s.action(&format!("on change of {}", s.local(local)), &handler.action);
            }
            s.views(&component.views);
        });
    }

    fn action(&mut self, head: &str, action: &Action) {
        let overlap = match action.overlap {
            Overlap::Together => "",
            Overlap::Exclusive => " exclusive",
            Overlap::Latest => " latest",
        };
        self.line(&format!("{head}{overlap}{}", self.names(&action.names)));
        self.inside(|s| s.statements(&action.body));
    }

    fn function(&self, function: &Function) -> String {
        let of = function.of.map(|id| format!("{}.", self.page.component(id).name));
        format!("{}{}", of.unwrap_or_default(), function.name)
    }

    fn parameters(&self, parameters: &[Parameter]) -> String {
        let written: Vec<String> = parameters
            .iter()
            .map(|p| {
                let default = p.default.as_ref().map(|d| format!(" = {}", self.expr(d)));
                format!("{}{}", self.declared(p.local), default.unwrap_or_default())
            })
            .collect();
        written.join(", ")
    }

    fn lets(&mut self, lets: &[Let]) {
        for one in lets {
            self.one_let(one);
        }
    }

    fn one_let(&mut self, one: &Let) {
        let word = if self.page.local(one.local).kind == LocalKind::Var { "var" } else { "let" };
        let text = format!("{word} {} = {}", self.declared(one.local), self.expr(&one.value));
        self.line(&text);
    }

    fn local(&self, id: LocalId) -> String {
        format!("{}#{}", self.page.local(id).name, id.0)
    }

    fn declared(&self, id: LocalId) -> String {
        let local = self.page.local(id);
        let binding = if local.kind == LocalKind::Binding { "$" } else { "" };
        format!("{binding}{}#{}: {}", local.name, id.0, self.page.written(&local.ty))
    }

    fn names(&self, names: &[LocalId]) -> String {
        if names.is_empty() {
            return String::new();
        }
        let names: Vec<String> = names.iter().map(|id| self.declared(*id)).collect();
        format!(" ({})", names.join(", "))
    }

    fn views(&mut self, views: &[View]) {
        for view in views {
            self.view(view);
        }
    }

    fn view(&mut self, view: &View) {
        match view {
            View::BuiltIn(view) => {
                self.line(&format!("{}{}", view.name, self.all_given(&view.given)));
                self.inside(|s| {
                    s.modifiers(&view.modifiers);
                    s.block(view.block.as_ref());
                });
            }
            View::Component(used) => {
                let component = self.page.component(used.component);
                let given: Vec<String> = component
                    .parameters
                    .iter()
                    .zip(&used.given)
                    .filter_map(|(p, value)| {
                        let value = self.value(value.as_ref()?);
                        Some(format!("{}: {value}", self.page.local(p.local).name))
                    })
                    .collect();
                self.line(&format!("component {}({})", component.name, given.join(", ")));
                self.inside(|s| {
                    s.modifiers(&used.modifiers);
                    for heard in &used.heard {
                        s.action(&format!("hears {}", s.page.event(heard.event).name), &heard.action);
                    }
                    s.views(&used.content);
                    for (slot, block) in component.slots.iter().zip(&used.slots) {
                        if let Some(block) = block {
                            let names = s.names(&block.names);
                            s.line(&format!("fills {}{names}", slot.name));
                            s.inside(|s| s.views(&block.views));
                        }
                    }
                });
            }
            View::If(branch) => self.branch(branch, &|s, views| s.views(views)),
            View::For { each, on_move } => {
                self.each(each, &|s, views| s.views(views));
                if let Some(action) = on_move {
                    self.action("when moved", action);
                }
            }
            View::Switch(switch) => self.switch(switch, &|s, views| s.views(views)),
            View::Let(one) => self.one_let(one),
            View::Slot { slot, given, otherwise, .. } => {
                let given: Vec<String> = given.iter().map(|e| self.expr(e)).collect();
                self.line(&format!("slot {}({}) otherwise", self.slots[*slot].name, given.join(", ")));
                self.inside(|s| s.views(otherwise));
            }
            View::Content(_) => self.line("content"),
        }
    }

    fn modifiers(&mut self, modifiers: &[Modifier]) {
        for modifier in modifiers {
            match modifier {
                Modifier::BuiltIn { name, given, block, .. } => {
                    self.line(&format!(".{name}{}", self.all_given(given)));
                    self.inside(|s| s.block(block.as_ref()));
                }
                Modifier::On { name, given, action, .. } => {
                    self.action(&format!(".{name}{}", self.all_given(given)), action);
                }
                Modifier::Extern { modifier, given, .. } => {
                    let external = self.page.external(*modifier);
                    let names = external.parameters.iter().map(|p| p.name.as_str());
                    self.line(&format!(".extern {}({})", external.path(), self.by_place(names, given)));
                }
                Modifier::Environment { values, .. } => {
                    let one = |(name, value): &(EnvironmentName, Expr)| {
                        format!("{}: {}", self.page.environment_name(*name), self.expr(value))
                    };
                    let values: Vec<String> = values.iter().map(one).collect();
                    self.line(&format!(".environment({})", values.join(", ")));
                }
            }
        }
    }

    fn block(&mut self, block: Option<&Block>) {
        let Some(block) = block else { return };
        if !block.names.is_empty() {
            let names = self.names(&block.names);
            self.line(&format!("given{names}"));
        }
        self.views(&block.views);
    }

    fn branch<T>(&mut self, branch: &If<T>, write: &dyn Fn(&mut Self, &[T])) {
        let conditions = branch.conditions.iter().map(|condition| match condition {
            Condition::Is(e) => self.expr(e),
            Condition::Has(one) => format!("let {} = {}", self.declared(one.local), self.expr(&one.value)),
        });
        self.line(&format!("if {}", conditions.collect::<Vec<_>>().join(" and ")));
        self.inside(|s| write(s, &branch.then));
        if !branch.otherwise.is_empty() {
            self.line("else");
            self.inside(|s| write(s, &branch.otherwise));
        }
    }

    fn each<T>(&mut self, each: &For<T>, write: &dyn Fn(&mut Self, &[T])) {
        let index = each.index.map(|i| format!(", {}", self.declared(i)));
        let key = each.key.as_ref().map(|k| format!(" key {}", self.expr(k)));
        let text = format!(
            "for {}{} in {}{}",
            self.declared(each.item),
            index.unwrap_or_default(),
            self.expr(&each.list),
            key.unwrap_or_default()
        );
        self.line(&text);
        self.inside(|s| write(s, &each.body));
    }

    fn switch<T>(&mut self, switch: &Switch<Vec<T>>, write: &dyn Fn(&mut Self, &[T])) {
        let value = self.expr(&switch.value);
        self.line(&format!("switch {value}"));
        self.inside(|s| {
            for case in &switch.cases {
                let patterns = s.patterns(&case.patterns);
                s.line(&format!("case {patterns}"));
                s.inside(|s| write(s, &case.body));
            }
            if let Some(otherwise) = &switch.otherwise {
                s.line("else");
                s.inside(|s| write(s, otherwise));
            }
        });
    }

    fn patterns(&self, patterns: &[Pattern]) -> String {
        let written: Vec<String> = patterns
            .iter()
            .map(|p| {
                let holds = p.holds.map(|local| format!("({})", self.declared(local)));
                format!(".{}{}", p.case, holds.unwrap_or_default())
            })
            .collect();
        written.join(", ")
    }

    fn statements(&mut self, statements: &[Statement]) {
        for statement in statements {
            self.statement(statement);
        }
    }

    fn statement(&mut self, statement: &Statement) {
        match statement {
            Statement::Let(one) => self.one_let(one),
            Statement::Change { target, how, .. } => {
                let target = self.target(target);
                let how = match how {
                    Change::Set(value) => format!("= {}", self.expr(value)),
                    Change::Append(value) => format!("append {}", self.expr(value)),
                    Change::Insert { value, at } => format!("insert {} at {}", self.expr(value), self.expr(at)),
                    Change::Remove { at } => format!("remove at {}", self.expr(at)),
                    Change::Move { from, before } => {
                        format!("move from {} before {}", self.expr(from), self.expr(before))
                    }
                };
                self.line(&format!("{target} {how}"));
            }
            Statement::Call(call) => self.line(&self.expr(call)),
            Statement::Emit { event, given, .. } => {
                let event = self.page.event(*event);
                let given: Vec<String> = event
                    .parameters
                    .iter()
                    .zip(given)
                    .map(|((name, _), e)| format!("{name}: {}", self.expr(e)))
                    .collect();
                self.line(&format!("emit {}({})", event.name, given.join(", ")));
            }
            Statement::Animate { curve, body, .. } => {
                self.line(&format!("animate {}", self.expr(curve)));
                self.inside(|s| s.statements(body));
            }
            Statement::Timer { kind, seconds, body, into, .. } => {
                let into = self.kept_in(into.as_ref());
                let kind = format!("{kind:?}").to_lowercase();
                self.line(&format!("{into}{kind} {}", self.expr(seconds)));
                self.inside(|s| s.statements(body));
            }
            Statement::Await { what, timeout, into, .. } => {
                let into = self.kept_in(into.as_ref());
                let timeout = timeout.as_ref().map(|t| format!(" (timeout: {})", self.expr(t)));
                self.line(&format!("{into}await{} {}", timeout.unwrap_or_default(), self.awaited(what)));
            }
            Statement::If(branch) => self.branch(branch, &|s, body| s.statements(body)),
            Statement::For(each) => self.each(each, &|s, body| s.statements(body)),
            Statement::Switch(switch) => self.switch(switch, &|s, body| s.statements(body)),
            Statement::Try { body, error, catch, .. } => {
                self.line("try");
                self.inside(|s| s.statements(body));
                let error = error.map(|e| format!(" {}", self.declared(e)));
                self.line(&format!("catch{}", error.unwrap_or_default()));
                self.inside(|s| s.statements(catch));
            }
            Statement::Return { value, .. } => {
                let value = value.as_ref().map(|v| format!(" {}", self.expr(v)));
                self.line(&format!("return{}", value.unwrap_or_default()));
            }
        }
    }

    fn kept_in(&self, into: Option<&Target>) -> String {
        let Some(target) = into else { return String::new() };
        match self.page.local(target.local).kind {
            LocalKind::Let => format!("let {} = ", self.declared(target.local)),
            _ => format!("{} = ", self.target(target)),
        }
    }

    fn awaited(&self, what: &Awaited) -> String {
        let list = |all: &[Awaited]| all.iter().map(|one| self.awaited(one)).collect::<Vec<_>>().join(", ");
        match what {
            Awaited::Extern { function, given } => {
                let external = self.page.external(*function);
                let names = external.parameters.iter().map(|p| p.name.as_str());
                format!("{}({})", external.path(), self.by_place(names, given))
            }
            Awaited::Function { function, given } => {
                let function = self.page.function(*function);
                let names = function.parameters.iter().map(|p| self.page.local(p.local).name.as_str());
                format!("func {}({})", self.function(function), self.by_place(names, given))
            }
            Awaited::Sleep(seconds) => format!("sleep({})", self.expr(seconds)),
            Awaited::All(all) => format!("all({})", list(all)),
            Awaited::Race(all) => format!("race({})", list(all)),
        }
    }

    fn target(&self, target: &Target) -> String {
        let mut out = self.local(target.local);
        for step in &target.steps {
            let _ = match step {
                Step::Field(name) => write!(out, ".{name}"),
                Step::Index(at) | Step::Key(at) => write!(out, "[{}]", self.expr(at)),
            };
        }
        out
    }

    fn value(&self, value: &Value) -> String {
        match value {
            Value::Expr(e) => self.expr(e),
            Value::Binding(target) => format!("${}", self.target(target)),
        }
    }

    fn all_given(&self, given: &[Given]) -> String {
        if given.is_empty() {
            return String::new();
        }
        let given: Vec<String> = given.iter().map(|g| format!("{}: {}", g.name, self.value(&g.value))).collect();
        format!("({})", given.join(", "))
    }

    fn by_place<'n>(&self, names: impl Iterator<Item = &'n str>, given: &[Option<Expr>]) -> String {
        let given: Vec<String> =
            names.zip(given).filter_map(|(name, e)| Some(format!("{name}: {}", self.expr(e.as_ref()?)))).collect();
        given.join(", ")
    }

    fn typed(&self, e: &Expr) -> String {
        format!("{}: {}", self.expr(e), self.page.written(&e.ty))
    }

    fn list(&self, list: &[Expr]) -> String {
        list.iter().map(|e| self.expr(e)).collect::<Vec<_>>().join(", ")
    }

    fn expr(&self, e: &Expr) -> String {
        match &e.kind {
            ExprKind::Nil => "nil".to_owned(),
            ExprKind::Bool(b) => b.to_string(),
            ExprKind::Int(n) => n.to_string(),
            ExprKind::Number(n) => format!("{n:?}"),
            ExprKind::Percent(n) => format!("{n}%"),
            ExprKind::Pixels(n) => format!("{n}px"),
            ExprKind::Color(c) => format!("#{c:08x}"),
            ExprKind::Text(text) => format!("{text:?}"),
            ExprKind::Join(pieces) => format!("join({})", self.list(pieces)),
            ExprKind::List(items) => format!("[{}]", self.list(items)),
            ExprKind::Dictionary(items) => {
                let items: Vec<String> =
                    items.iter().map(|(k, v)| format!("{}: {}", self.expr(k), self.expr(v))).collect();
                if items.is_empty() { "[:]".to_owned() } else { format!("[{}]", items.join(", ")) }
            }
            ExprKind::Record(values) => {
                let Type::Declared(id) = e.ty else { return format!("?({})", self.list(values)) };
                let declared = self.page.declared(id);
                let Shape::Record(fields) = &declared.shape else { return format!("?({})", self.list(values)) };
                let fields: Vec<String> =
                    fields.iter().zip(values).map(|(f, v)| format!("{}: {}", f.name, self.expr(v))).collect();
                format!("{}({})", declared.name, fields.join(", "))
            }
            ExprKind::Copy { of, changes } => {
                let changes: Vec<String> =
                    changes.iter().map(|(name, v)| format!("{name}: {}", self.expr(v))).collect();
                format!("copy({}, {})", self.expr(of), changes.join(", "))
            }
            ExprKind::Case { name, holds } => {
                let holds = holds.as_ref().map(|h| format!("({})", self.expr(h)));
                format!("{}.{name}{}", self.page.written(&e.ty), holds.unwrap_or_default())
            }
            ExprKind::Cases => format!("cases of {}", self.page.written(&e.ty)),
            ExprKind::Make { choice, given } => {
                let choice = choice.map(|c| format!(".{c}")).unwrap_or_default();
                format!("{}{choice}{}", self.page.written(&e.ty), self.all_given(given))
            }
            ExprKind::App { kind, name } => format!("app {} {name:?}", kind.word()),
            ExprKind::Local(id) => self.local(*id),
            ExprKind::Constant(id) => format!("constant {}", self.page.constant(*id).name),
            ExprKind::Environment(name) => format!("env.{}", self.page.environment_name(*name)),
            ExprKind::Field { of, name, optional } => {
                format!("{}{}.{name}", self.expr(of), if *optional { "?" } else { "" })
            }
            ExprKind::Index { of, at } => format!("{}[{}]", self.expr(of), self.expr(at)),
            ExprKind::Key { of, at } => format!("{}[key {}]", self.expr(of), self.expr(at)),
            ExprKind::Widen(of) => format!("number({})", self.expr(of)),
            ExprKind::Unary(op, of) => format!("({op:?} {})", self.expr(of)).to_lowercase(),
            ExprKind::Binary(op, a, b) => format!("({} {} {})", self.expr(a), sign(*op), self.expr(b)),
            ExprKind::Choose { condition, then, otherwise } => {
                format!("({} ? {} : {})", self.expr(condition), self.expr(then), self.expr(otherwise))
            }
            ExprKind::Switch(switch) => {
                let mut cases: Vec<String> = switch
                    .cases
                    .iter()
                    .map(|c| format!("{}: {}", self.patterns(&c.patterns), self.expr(&c.body)))
                    .collect();
                cases.extend(switch.otherwise.as_ref().map(|e| format!("else: {}", self.expr(e))));
                format!("switch({}, {})", self.expr(&switch.value), cases.join(", "))
            }
            ExprKind::Lambda { names, body } => {
                let names: Vec<String> = names.iter().map(|id| self.declared(*id)).collect();
                format!("(({}) => {})", names.join(", "), self.expr(body))
            }
            ExprKind::Call { what, given } => {
                let written: Vec<String> =
                    given.iter().map(|e| e.as_ref().map_or("default".to_owned(), |e| self.expr(e))).collect();
                let given = written.join(", ");
                match what {
                    Called::BuiltIn { name, .. } => format!("{name}({given})"),
                    Called::Function(id) => format!("func {}({given})", self.function(self.page.function(*id))),
                    Called::Extern(id) => format!("extern {}({given})", self.page.external(*id).path()),
                    Called::Local(id) => format!("{}({given})", self.local(*id)),
                }
            }
        }
    }
}

pub fn sign(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::Add => "+",
        BinaryOp::Sub => "-",
        BinaryOp::Mul => "*",
        BinaryOp::Div => "/",
        BinaryOp::Mod => "%",
        BinaryOp::Eq => "==",
        BinaryOp::Ne => "!=",
        BinaryOp::Lt => "<",
        BinaryOp::Le => "<=",
        BinaryOp::Gt => ">",
        BinaryOp::Ge => ">=",
        BinaryOp::And => "&&",
        BinaryOp::Or => "||",
        BinaryOp::Coalesce => "??",
    }
}
