use std::collections::BTreeSet;

use loom_compiler::next::keys::Press;
use loom_compiler::next::syntax::*;
use loom_compiler::next::table::{self, Argument as Takes, Default, Entry, Form, Holds, Repeats};

use crate::pages;

struct Names {
    page: String,
    views: BTreeSet<String>,
    modifiers: BTreeSet<String>,
    functions: BTreeSet<String>,
    found: Vec<String>,
}

#[test]
fn every_name_of_the_pages_is_built_in_or_declared() {
    let all: Vec<(String, File)> =
        pages::all().iter().map(|(name, text)| (name.clone(), pages::read(name, text))).collect();
    let shared = &all.iter().find(|(name, _)| name == "parts.loom").unwrap().1;
    let mut found = Vec::new();
    for (page, file) in &all {
        let mut names = Names {
            page: page.clone(),
            views: BTreeSet::new(),
            modifiers: BTreeSet::new(),
            functions: BTreeSet::new(),
            found: Vec::new(),
        };
        names.declare(file);
        if !file.imports.is_empty() {
            names.declare(shared);
        }
        names.file(file);
        found.append(&mut names.found);
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn a_component_sends_its_own_events_and_hears_those_of_its_looks() {
    for (name, text) in pages::all() {
        let file = pages::read(&name, &text);
        for declaration in &file.declarations {
            let Declaration::Component(component) = declaration else { continue };
            let events = component.members.iter().filter_map(|member| match member {
                Member::Event(event) => Some(event.name.text.as_str()),
                _ => None,
            });
            let events: Vec<&str> = events.collect();
            let written = format!("{component:?}");
            for emitted in written.split("Emit { name: Name { text: \"").skip(1) {
                let emitted = emitted.split('"').next().unwrap();
                assert!(events.contains(&emitted), "{name}: {} has no event {emitted}", component.name.text);
            }
            let looks = file.declarations.iter().filter_map(|declaration| match declaration {
                Declaration::Look(look) if look.of.text == component.name.text => Some(&look.members),
                _ => None,
            });
            let of_looks = looks.flatten().filter_map(|member| match member {
                Member::Event(event) => Some(event.name.text.as_str()),
                _ => None,
            });
            let of_looks: BTreeSet<&str> = of_looks.collect();
            for member in &component.members {
                let Member::On(Handler { hears: Hears::Event { name: event, .. }, .. }) = member else { continue };
                let is_sent = of_looks.contains(event.text.as_str());
                assert!(is_sent, "{name}: no look of {} sends {}", component.name.text, event.text);
            }
        }
    }
}

fn written<'a>(entry: &'a Entry, given: &'a [Argument]) -> Vec<&'a str> {
    let mut placed = entry.forms[0].arguments.iter().filter(|argument| !argument.labelled);
    let name = |argument: &'a Argument| match &argument.label {
        Some(label) => label.text.as_str(),
        None => placed.next().map_or("", |argument| argument.name),
    };
    given.iter().map(name).collect()
}

impl Names {
    fn fail(&mut self, what: String) {
        self.found.push(format!("{}: {what}", self.page));
    }

    fn declare(&mut self, file: &File) {
        for declaration in &file.declarations {
            match declaration {
                Declaration::Record(d) => drop(self.functions.insert(d.name.text.clone())),
                Declaration::Function(d) => drop(self.functions.insert(d.name.text.clone())),
                Declaration::Component(d) => {
                    self.views.insert(d.name.text.clone());
                    d.members.iter().for_each(|member| self.declare_member(member));
                }
                Declaration::Layout(d) => drop(self.views.insert(d.name.text.clone())),
                Declaration::Extern(d) => self.declare_extern(d),
                _ => {}
            }
        }
    }

    fn declare_member(&mut self, member: &Member) {
        match member {
            Member::Function(function) => drop(self.functions.insert(function.name.text.clone())),
            Member::Extern(external) => self.declare_extern(external),
            Member::Event(event) => drop(self.modifiers.insert(table::modifier_of(&event.name.text))),
            _ => {}
        }
    }

    fn declare_extern(&mut self, external: &Extern) {
        let library = match external {
            Extern::Library { name, .. } => format!("{}.", name.text),
            Extern::Item(_) => String::new(),
        };
        for item in external.items() {
            let ExternItem::Code { kind, name, .. } = item else { continue };
            let name = format!("{library}{}", name.text);
            match kind {
                kind if kind.is_view() => self.views.insert(name),
                CodeKind::Modifier => self.modifiers.insert(name),
                _ => self.functions.insert(name),
            };
        }
    }

    fn file(&mut self, file: &File) {
        for declaration in &file.declarations {
            match declaration {
                Declaration::Constant(d) => self.expr(&d.value),
                Declaration::Function(d) => self.function(d),
                Declaration::Component(d) => {
                    d.members.iter().for_each(|member| self.member(member));
                    self.views(&d.views);
                }
                Declaration::Look(d) => self.views(&d.views),
                Declaration::Test(d) => {
                    let names = ["show", "expect", "advance", "frame", "find", "tap", "open"];
                    self.functions.extend(names.map(str::to_owned));
                    self.functions.extend(self.views.iter().cloned());
                    self.statements(&d.body);
                }
                _ => {}
            }
        }
    }

    fn function(&mut self, function: &Function) {
        for parameter in &function.parameters {
            if matches!(parameter.ty.kind, TypeKind::Function(..)) {
                self.functions.insert(parameter.name.text.clone());
            }
        }
        match &function.body {
            FunctionBody::Value(value) => self.expr(value),
            FunctionBody::Actions(body) => self.statements(body),
        }
    }

    fn member(&mut self, member: &Member) {
        match member {
            Member::State(state) => {
                self.expr(&state.first);
                state.source.iter().for_each(|source| self.expr(source));
            }
            Member::Let(constant) => self.expr(&constant.value),
            Member::Driven(driven) => self.expr(&driven.value),
            Member::On(handler) => self.statements(&handler.body),
            Member::Function(function) => self.function(function),
            Member::Event(_) | Member::Extern(_) => {}
        }
    }

    fn views(&mut self, views: &[View]) {
        for view in views {
            match view {
                View::Call(call) => self.view(call),
                View::If(branch) => {
                    self.conditions(&branch.conditions);
                    self.views(&branch.then);
                    branch.otherwise.iter().for_each(|otherwise| self.views(&otherwise.body));
                }
                View::For(each) => {
                    self.expr(&each.list);
                    self.views(&each.body);
                    self.all_modifiers(table::EACH, &each.modifiers);
                }
                View::Switch(switch) => {
                    self.expr(&switch.value);
                    switch.cases.iter().for_each(|case| self.views(&case.body));
                    switch.otherwise.iter().for_each(|otherwise| self.views(&otherwise.body));
                }
                View::Let(constant) => self.expr(&constant.value),
                View::Slot(slot) => {
                    self.arguments(&slot.arguments);
                    slot.block.iter().for_each(|block| self.block(block));
                }
                View::Fill(fill) => self.block(&fill.block),
                View::Content(_) => {}
            }
        }
    }

    fn view(&mut self, call: &ViewCall) {
        let name = &call.name.text;
        match table::view(name) {
            _ if self.views.contains(name) => {}
            Some(entry) => self.fits(name, entry.forms, &[], &call.arguments, call.block.as_ref()),
            None => self.fail(format!("there is no view {name}")),
        }
        self.arguments(&call.arguments);
        call.block.iter().for_each(|block| self.block(block));
        self.all_modifiers(&call.name.text, &call.modifiers);
    }

    fn all_modifiers(&mut self, view: &str, modifiers: &[Modifier]) {
        let mut set = BTreeSet::new();
        for modifier in modifiers {
            let name = &modifier.name.text;
            match table::modifier(name) {
                _ if self.modifiers.contains(name) => {}
                Some(entry) => {
                    if !self.views.contains(view) && !entry.fits(view) {
                        self.fail(format!("{view} takes no {name}"));
                    }
                    self.fits(name, entry.forms, entry.states, &modifier.arguments, modifier.block.as_ref());
                    let written = written(entry, &modifier.arguments);
                    for property in table::sets(name, &written).iter().map(|set| set.property) {
                        let is_new = set.insert((property.of.to_owned(), property.part.to_owned()));
                        if !is_new && table::repeats(name) == Repeats::Never {
                            self.fail(format!("{view} has {property:?} twice"));
                        }
                    }
                    if name == "onKey" {
                        self.key(&modifier.arguments[0]);
                    }
                }
                None => self.fail(format!("there is no modifier {name}")),
            }
            self.arguments(&modifier.arguments);
            modifier.block.iter().for_each(|block| self.block(block));
        }
    }

    fn key(&mut self, argument: &Argument) {
        let ArgumentValue::Value(Expr { kind: ExprKind::Text(pieces), .. }) = &argument.value else { return };
        let [Piece::Text(text)] = pieces.as_slice() else { return };
        if let Err(mistake) = Press::read(text) {
            self.fail(format!("{text} is no key: {mistake:?}"));
        }
    }

    fn fits(&mut self, name: &str, forms: &[Form], states: &[&str], given: &[Argument], block: Option<&Block>) {
        let labels: Vec<&str> = given.iter().filter_map(|a| a.label.as_ref()).map(|l| l.text.as_str()).collect();
        let by_place = given.len() - labels.len();
        let runs = block.is_some_and(|block| matches!(block.body, BlockBody::Actions(_)));
        let fits = |form: &&Form| {
            let of_form = |label: &str| form.argument(label).is_some();
            let is_known = labels.iter().all(|label| {
                of_form(label) || runs && table::OVERLAP.iter().any(|a| a.name == *label) || states.contains(label)
            });
            let placed: Vec<&Takes> = form.arguments.iter().filter(|a| !a.labelled).collect();
            let has_room = by_place <= placed.len() || placed.last().is_some_and(|a| a.many);
            let has_all = form.arguments.iter().all(|a| {
                a.default != Default::Needed
                    || labels.contains(&a.name)
                    || placed.iter().take(by_place).any(|placed| placed.name == a.name)
            });
            let holds = block.map(|block| match block.body {
                BlockBody::Views(_) => Holds::Views,
                BlockBody::Actions(_) => Holds::Actions,
            });
            let is_right_block = match (&form.block, holds) {
                (Some(block), Some(holds)) => block.holds == holds,
                (Some(block), None) => !block.needed,
                (None, holds) => holds.is_none(),
            };
            is_known && has_room && has_all && is_right_block
        };
        if !forms.iter().any(|form| fits(&form)) {
            self.fail(format!("no form of {name} takes {by_place} by place, {labels:?} and this block"));
        }
    }

    fn block(&mut self, block: &Block) {
        match &block.body {
            BlockBody::Views(views) => self.views(views),
            BlockBody::Actions(statements) => self.statements(statements),
        }
    }

    fn conditions(&mut self, conditions: &[Condition]) {
        for condition in conditions {
            match condition {
                Condition::Is(value) | Condition::Has { value: Some(value), .. } => self.expr(value),
                Condition::Has { value: None, .. } => {}
            }
        }
    }

    fn arguments(&mut self, arguments: &[Argument]) {
        for argument in arguments {
            if let ArgumentValue::Value(value) = &argument.value {
                self.expr(value);
            }
        }
    }

    fn statements(&mut self, statements: &[Statement]) {
        for statement in statements {
            match statement {
                Statement::Let(constant) | Statement::Var(constant) => self.expr(&constant.value),
                Statement::Change { value, .. } | Statement::Do(value) => self.expr(value),
                Statement::Emit { arguments, .. } => self.arguments(arguments),
                Statement::Animate { curve, body, .. } => {
                    self.expr(curve);
                    self.statements(body);
                }
                Statement::If(branch) => {
                    self.conditions(&branch.conditions);
                    self.statements(&branch.then);
                    branch.otherwise.iter().for_each(|otherwise| self.statements(&otherwise.body));
                }
                Statement::For(each) => {
                    self.expr(&each.list);
                    self.statements(&each.body);
                }
                Statement::Switch(switch) => {
                    self.expr(&switch.value);
                    switch.cases.iter().for_each(|case| self.statements(&case.body));
                    switch.otherwise.iter().for_each(|otherwise| self.statements(&otherwise.body));
                }
                Statement::Try { body, catch, .. } => {
                    self.statements(body);
                    self.statements(&catch.body);
                }
                Statement::Return { value, .. } => value.iter().for_each(|value| self.expr(value)),
            }
        }
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Text(pieces) => pieces.iter().for_each(|piece| {
                if let Piece::Value(value) = piece {
                    self.expr(value);
                }
            }),
            ExprKind::List(items) => items.iter().for_each(|item| self.expr(item)),
            ExprKind::Dictionary(pairs) => pairs.iter().for_each(|(_, value)| self.expr(value)),
            ExprKind::Copy { of, changes } => {
                self.expr(of);
                changes.iter().for_each(|(_, value)| self.expr(value));
            }
            ExprKind::Member { of, name, .. } => {
                let is_environment = matches!(&of.kind, ExprKind::Name(of) if of == "env");
                let own = ["barHeight", "isSmall"];
                if is_environment && table::environment(&name.text).is_none() && !own.contains(&name.text.as_str()) {
                    self.fail(format!("there is no env.{}", name.text));
                }
                self.expr(of);
            }
            ExprKind::Index { of, at } | ExprKind::Binary(_, of, at) => {
                self.expr(of);
                self.expr(at);
            }
            ExprKind::Call { of, arguments } => {
                self.call(of, arguments);
                self.arguments(arguments);
            }
            ExprKind::Unary(_, of) | ExprKind::Lambda { body: of, .. } | ExprKind::Await { call: of, .. } => {
                self.expr(of)
            }
            ExprKind::Choose { condition, then, otherwise } => {
                [condition, then, otherwise].iter().for_each(|e| self.expr(e));
            }
            ExprKind::Switch(switch) => {
                switch.cases.iter().for_each(|case| self.expr(&case.body));
                switch.otherwise.iter().for_each(|otherwise| self.expr(&otherwise.body));
            }
            ExprKind::Timer { seconds, body, .. } => {
                self.expr(seconds);
                self.statements(body);
            }
            _ => {}
        }
    }

    fn call(&mut self, of: &Expr, arguments: &[Argument]) {
        let words = ["all", "race", "toggle", "append", "insert", "remove", "move"];
        match &of.kind {
            ExprKind::Name(name) => {
                let is_known = self.functions.contains(name) || words.contains(&name.as_str());
                let is_shape = table::shape(name).is_some();
                match table::function(name) {
                    _ if is_known || is_shape => {}
                    Some(entry) => self.fits(name, entry.forms, &[], arguments, None),
                    None => self.fail(format!("there is no function {name}")),
                }
            }
            ExprKind::Member { of, name, .. } => {
                let qualified = match &of.kind {
                    ExprKind::Name(library) => format!("{library}.{}", name.text),
                    _ => String::new(),
                };
                if let Some(entry) = table::function(&qualified) {
                    return self.fits(&qualified, entry.forms, &[], arguments, None);
                }
                let is_known = self.functions.contains(&qualified) || self.functions.contains(&name.text);
                if !is_known && !words.contains(&name.text.as_str()) {
                    match table::function(&name.text) {
                        Some(entry) => {
                            let value = Expr { kind: ExprKind::Nil, place: of.place };
                            let mut all = vec![Argument { label: None, value: ArgumentValue::Value(value) }];
                            all.extend(arguments.iter().cloned());
                            self.fits(&name.text, entry.forms, &[], &all, None);
                        }
                        None => self.fail(format!("there is no function {}", name.text)),
                    }
                }
                self.expr(of);
            }
            _ => self.expr(of),
        }
    }
}
