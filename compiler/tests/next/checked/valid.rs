use std::collections::{HashMap, HashSet};

use loom_compiler::next::checked::*;
use loom_compiler::next::table::{self, Argument, Default, Form, Holds, Kind, Property, Repeats};
use loom_compiler::next::types::Ties;

pub fn mistakes(page: &Page) -> Vec<String> {
    let mut valid = Valid {
        page,
        component: None,
        generics: Vec::new(),
        scope: Vec::new(),
        sent: HashSet::new(),
        declared: HashSet::new(),
        result: Type::Nil,
        waits: false,
        runs_once: false,
        acts: false,
        found: Vec::new(),
    };
    valid.page();
    valid.found
}

struct Valid<'a> {
    page: &'a Page,
    component: Option<ComponentId>,
    generics: Vec<String>,
    scope: Vec<LocalId>,
    sent: HashSet<u32>,
    declared: HashSet<LocalId>,
    result: Type,
    waits: bool,
    runs_once: bool,
    acts: bool,
    found: Vec<String>,
}

#[derive(Clone, Copy)]
enum Held<'a> {
    Nothing,
    Views(&'a Block),
    Runs(&'a Action),
}

#[derive(Clone, Copy, PartialEq)]
enum Stands {
    InAnExpression,
    Alone,
    AfterFrom,
}

struct Wanted {
    name: String,
    types: Vec<Type>,
    needed: bool,
}

impl Wanted {
    fn new(name: &str, ty: &Type, default: Option<&Expr>) -> Wanted {
        Wanted { name: name.into(), types: vec![ty.clone()], needed: default.is_none() }
    }
}

impl<'a> Valid<'a> {
    fn fail(&mut self, what: impl Into<String>) {
        self.found.push(what.into());
    }

    fn written(&self, ty: &Type) -> String {
        self.page.written(ty)
    }

    fn inside(&mut self, check: impl FnOnce(&mut Self)) {
        let outside = self.scope.len();
        check(self);
        self.scope.truncate(outside);
    }

    fn declare(&mut self, id: LocalId, kinds: &[LocalKind]) {
        let local = self.page.local(id);
        if !kinds.contains(&local.kind) {
            self.fail(format!("{} is declared as {:?}", local.name, local.kind));
        }
        if !self.declared.insert(id) {
            self.fail(format!("{} is declared twice", local.name));
        }
        self.settled(&local.name, &local.ty);
        self.scope.push(id);
    }

    fn settled(&mut self, what: &str, ty: &Type) {
        fn is_settled(ty: &Type, generics: &[String]) -> bool {
            match ty {
                Type::Wrong | Type::Nil => false,
                Type::Generic(name) => generics.contains(name),
                Type::List(of) | Type::Dictionary(of) | Type::Optional(of) => is_settled(of, generics),
                Type::Function(from, to) => from.iter().all(|ty| is_settled(ty, generics)) && is_settled(to, generics),
                _ => true,
            }
        }
        if !is_settled(ty, &self.generics) {
            self.fail(format!("{what} is of type {}", self.written(ty)));
        }
    }

    fn once<'n>(&mut self, of: &str, names: impl Iterator<Item = &'n str>) {
        let mut seen = HashSet::new();
        for name in names {
            if !seen.insert(name) {
                self.fail(format!("{of}: {name} is there twice"));
            }
        }
    }

    fn page(&mut self) {
        let page = self.page;
        for declared in &page.types {
            match &declared.shape {
                Shape::Record(fields) => {
                    self.once(&declared.name, fields.iter().map(|field| field.name.as_str()));
                    for field in fields {
                        self.settled(&field.name, &field.ty);
                        field.default.iter().for_each(|default| self.goes(&field.name, default, &field.ty));
                    }
                }
                Shape::Enum(cases) => {
                    self.once(&declared.name, cases.iter().map(|case| case.name.as_str()));
                    cases.iter().filter_map(|case| case.holds.as_ref()).for_each(|ty| self.settled("a case", ty));
                }
            }
        }
        for (i, event) in page.events.iter().enumerate() {
            let is_same = |other: &Event| other.name == event.name && other.parameters == event.parameters;
            if page.events[..i].iter().any(is_same) {
                self.fail(format!("the event {} is there twice", event.name));
            }
            if event.name == "link" && event.parameters != [("url".into(), Type::String)] {
                self.fail("the event link gives a url: string, and nothing else");
            }
            event.parameters.iter().for_each(|(name, ty)| self.settled(name, ty));
        }
        for external in &page.externs {
            match &external.result {
                Some(ty) => self.settled(&external.path(), ty),
                None if matches!(external.kind, CodeKind::Source | CodeKind::Function) => {
                    self.fail(format!("{} gives nothing", external.path()));
                }
                None => {}
            }
            for parameter in &external.parameters {
                self.settled(&parameter.name, &parameter.ty);
                parameter.default.iter().for_each(|default| self.goes(&parameter.name, default, &parameter.ty));
            }
        }
        for constant in &page.constants {
            self.settled(&constant.name, &constant.value.ty);
            self.expr(&constant.value);
        }
        self.once("the environment", page.environments.iter().map(|one| one.name.as_str()));
        for one in &page.environments {
            self.settled(&one.name, &one.ty);
            self.goes(&one.name, &one.default, &one.ty);
        }
        for i in 0..page.components.len() {
            self.component(ComponentId(i as u32));
        }
        for (i, function) in page.functions.iter().enumerate() {
            let is_same =
                |f: &Function| (f.of, f.place.file, &f.name) == (function.of, function.place.file, &function.name);
            if page.functions[..i].iter().any(is_same) {
                self.fail(format!("the function {} is there twice", function.name));
            }
            self.function(function);
        }
    }

    fn component(&mut self, id: ComponentId) {
        let component = self.page.component(id);
        self.component = Some(id);
        let is_instance = !component.states.is_empty() || !component.handlers.is_empty();
        if is_instance && self.page.opened != id {
            self.fail(format!("{} isn't the page, and has states or handlers", component.name));
        }
        for (i, handler) in component.handlers.iter().enumerate() {
            if component.handlers[..i].iter().any(|other| other.hears == handler.hears) {
                self.fail(format!("{} hears one thing twice", component.name));
            }
        }
        let heard: Vec<String> =
            component.sends.iter().map(|id| table::modifier_of(&self.page.event(*id).name)).collect();
        self.once(&component.name, heard.iter().map(String::as_str));
        for event in &component.events {
            self.sends(*event);
            let name = &self.page.event(*event).name;
            if self.page.opened != id && !self.is_imported(component) && is_taken(name) {
                self.fail(format!("{} isn't the page, and declares {name}", component.name));
            }
        }
        if self.page.opened == id {
            for slot in component.slots.iter().filter(|slot| slot.needed) {
                self.fail(format!("nobody fills {} of the page", slot.name));
            }
        }
        component.slots.iter().for_each(|slot| slot.gives.iter().for_each(|ty| self.settled(&slot.name, ty)));
        self.inside(|v| {
            v.parameters(&component.parameters);
            for state in &component.states {
                v.runs_once = true;
                v.goes("a state", &state.first, &v.page.local(state.local).ty);
                v.runs_once = false;
                v.read_by_functions(component, &state.first);
                if state.source.is_none() {
                    v.declare(state.local, &[LocalKind::State]);
                }
            }
            for state in component.states.iter().filter(|state| state.source.is_some()) {
                v.declare(state.local, &[LocalKind::State]);
            }
            component.lets.iter().for_each(|one| v.one_let(one));
            for state in &component.states {
                if let Some(source) = &state.source {
                    v.stands(source, Stands::AfterFrom);
                    v.takes("a source", source, &v.page.local(state.local).ty);
                }
            }
            component.handlers.iter().for_each(|handler| v.handler(component, handler));
            v.views(&component.views);
        });
        let sent = std::mem::take(&mut self.sent);
        for event in component.sends.iter().filter(|id| !sent.contains(&id.0)) {
            self.fail(format!("{} never sends {}", component.name, self.page.event(*event).name));
        }
        self.component = None;
    }

    fn is_imported(&self, component: &Component) -> bool {
        component.place.file != self.page.component(self.page.opened).place.file
    }

    fn read_by_functions(&mut self, component: &Component, first: &Expr) {
        let mut read = vec![format!("{first:?}")];
        let mut called = Vec::new();
        while let Some(body) = read.pop() {
            for (id, function) in self.page.functions.iter().enumerate() {
                if !called.contains(&id) && body.contains(&format!("{:?}", FunctionId(id as u32))) {
                    called.push(id);
                    read.push(format!("{:?}", function.body));
                }
            }
        }
        let bodies: Vec<String> = called.iter().map(|id| format!("{:?}", self.page.functions[*id].body)).collect();
        let states = component.states.iter().map(|state| state.local);
        for local in states.chain(component.lets.iter().map(|one| one.local)) {
            if bodies.iter().any(|body| body.contains(&format!("{local:?}"))) {
                self.visible(local);
            }
        }
    }

    fn parameters(&mut self, parameters: &[Parameter]) {
        for parameter in parameters {
            let local = self.page.local(parameter.local);
            parameter.default.iter().for_each(|default| self.goes("a default", default, &local.ty));
        }
        for parameter in parameters {
            self.declare(parameter.local, &[LocalKind::Parameter, LocalKind::Binding]);
        }
    }

    fn handler(&mut self, component: &Component, handler: &Handler) {
        let page = self.page;
        let Hears::Source(id) = handler.hears;
        let has_source = component.states.iter().any(|state| state.local == id && state.source.is_some());
        if !has_source {
            self.fail(format!("{} has no source", page.local(id).name));
        }
        if handler.action.names.len() == 1 {
            self.fail(format!("a change of {} names one of its two values", page.local(id).name));
        }
        let ty = Some(page.local(id).ty.clone());
        self.action("a change", &handler.action, &[ty.clone(), ty]);
    }

    fn action(&mut self, of: &str, action: &Action, gives: &[Option<Type>]) {
        self.names(of, &action.names, gives);
        self.inside(|v| {
            action.names.iter().for_each(|id| v.declare(*id, &[LocalKind::Given]));
            v.apart(&action.body);
        });
    }

    fn sends(&mut self, event: EventId) {
        let component = self.component.map(|id| self.page.component(id));
        let name = &self.page.event(event).name;
        self.sent.insert(event.0);
        match component {
            Some(component) if component.sends.contains(&event) => {}
            Some(component) => self.fail(format!("{} sends {name}, and doesn't say so", component.name)),
            None => self.fail(format!("nobody sends {name}")),
        }
    }

    fn function(&mut self, function: &Function) {
        let page = self.page;
        self.component = function.of;
        let gives_nothing = function.result == Type::Nil && matches!(function.body, FunctionBody::Actions(_));
        if function.is_public && (function.of != Some(page.opened) || !gives_nothing) {
            self.fail(format!("the app can't call {}", function.name));
        }
        let opened = page.component(page.opened);
        let mut events = opened.events.iter().chain(&opened.sends).map(|id| page.event(*id));
        if function.is_public && events.any(|event| event.name == function.name) {
            self.fail(format!("the page sends {}, and the app calls it", function.name));
        }
        for parameter in function.parameters.iter().filter(|_| function.is_public) {
            let local = page.local(parameter.local);
            if local.kind == LocalKind::Binding || !is_of_app(&local.ty) {
                self.fail(format!("the app can't give {}", local.name));
            }
        }
        let types = function.parameters.iter().map(|parameter| &page.local(parameter.local).ty);
        self.generics = types.flat_map(generics).collect();
        self.inside(|v| {
            if let Some(component) = function.of.map(|id| page.component(id)) {
                v.scope.extend(component.parameters.iter().map(|parameter| parameter.local));
                v.scope.extend(component.states.iter().map(|state| state.local));
                v.scope.extend(component.lets.iter().map(|one| one.local));
            }
            v.parameters(&function.parameters);
            match &function.body {
                FunctionBody::Value { lets, result } => {
                    v.settled(&function.name, &function.result);
                    lets.iter().for_each(|one| v.one_let(one));
                    v.goes("the result", result, &function.result);
                    if function.waits {
                        v.fail(format!("{} never waits", function.name));
                    }
                }
                FunctionBody::Actions(statements) => {
                    v.result = function.result.clone();
                    v.waits = false;
                    v.statements(statements);
                    v.result = Type::Nil;
                    if v.waits && !function.waits {
                        v.fail(format!("{} waits, and doesn't say so", function.name));
                    }
                    if function.result != Type::Nil && !always_returns(statements) {
                        v.fail(format!("{} can end without a result", function.name));
                    }
                }
            }
        });
        self.generics.clear();
        self.component = None;
    }

    fn one_let(&mut self, one: &Let) {
        self.goes("a let", &one.value, &self.page.local(one.local).ty);
        self.declare(one.local, &[LocalKind::Let, LocalKind::Var]);
    }

    fn views(&mut self, views: &[View]) {
        self.inside(|v| views.iter().for_each(|view| v.view(view)));
    }

    fn type_shown(&self, view: &BuiltIn) -> Option<Type> {
        match &view.given.first()?.value {
            Value::Expr(e) => Some(e.ty.clone()),
            Value::Binding(target) => self.type_at(target),
        }
    }

    fn view(&mut self, view: &View) {
        let page = self.page;
        match view {
            View::BuiltIn(view) => {
                match table::view(view.name) {
                    Some(entry) => {
                        let block = view.block.as_ref().map_or(Held::Nothing, Held::Views);
                        self.built_in(view.name, None, entry.forms, &[], &view.given, block, Ties::default());
                    }
                    None => self.fail(format!("there is no view {}", view.name)),
                }
                let shown = shown(self.type_shown(view));
                self.modifiers(view.name, &view.modifiers, &shown);
            }
            View::Component(used) => self.used(used),
            View::If(branch) => {
                self.branch(branch, |v, views| v.views(views));
            }
            View::For { each, on_move } => {
                let is_plain = |ty: &Type| matches!(ty, Type::String | Type::Int | Type::Number);
                if each.key.is_none() && !is_plain(&page.local(each.item).ty) {
                    self.fail(format!("for {} needs a key", page.local(each.item).name));
                }
                if let Some(key) = &each.key
                    && !is_plain(&key.ty)
                    && !self.is_bare_enum(&key.ty)
                {
                    self.fail(format!("a key is {}", self.written(&key.ty)));
                }
                self.each(each, |v, views| v.views(views));
                if let Some(action) = on_move {
                    let key = each.key.as_ref().map_or(&page.local(each.item).ty, |key| &key.ty);
                    self.action("onMove", action, &[Some(Type::BuiltInOf("Move", Box::new(key.clone())))]);
                }
            }
            View::Switch(switch) => self.switch(switch, |v, views| v.views(views)),
            View::Let(one) => self.one_let(one),
            View::Slot { slot, given, otherwise, .. } => {
                let component = self.component.map(|id| page.component(id));
                match component.and_then(|component| component.slots.get(*slot)) {
                    Some(slot) => {
                        let wanted: Vec<Wanted> =
                            slot.gives.iter().map(|ty| Wanted::new(&slot.name, ty, None)).collect();
                        let given: Vec<Option<&Expr>> = given.iter().map(Some).collect();
                        self.by_place(&slot.name, &wanted, &given);
                    }
                    None => self.fail(format!("there is no slot {slot}")),
                }
                self.views(otherwise);
            }
            View::Content(_) => {}
        }
    }

    fn used(&mut self, used: &Use) {
        let page = self.page;
        let component = page.component(used.component);
        if used.given.len() != component.parameters.len() || used.slots.len() != component.slots.len() {
            self.fail(format!("{} has other parameters or slots", component.name));
        }
        for (parameter, value) in component.parameters.iter().zip(&used.given) {
            let local = page.local(parameter.local);
            match (value, local.kind) {
                (Some(Value::Expr(e)), LocalKind::Parameter) => self.goes(&local.name, e, &local.ty),
                (Some(Value::Binding(target)), LocalKind::Binding) => self.bound(&local.name, target, &local.ty),
                (None, _) if parameter.default.is_some() => {}
                _ => self.fail(format!("{} isn't given as it has to be", local.name)),
            }
        }
        for (slot, block) in component.slots.iter().zip(&used.slots) {
            match block {
                Some(Block { names, views }) => {
                    self.names(&slot.name, names, &slot.gives.iter().map(|ty| Some(ty.clone())).collect::<Vec<_>>());
                    self.inside(|v| {
                        names.iter().for_each(|id| v.declare(*id, &[LocalKind::Given]));
                        v.views(views);
                    });
                }
                None if !slot.needed => {}
                _ => self.fail(format!("{} needs views", slot.name)),
            }
        }
        self.views(&used.content);
        if page.opened == used.component || self.is_imported(component) {
            for event in component.events.iter().map(|id| page.event(*id)).filter(|event| is_taken(&event.name)) {
                self.fail(format!("{} declares {}, and is used here", component.name, event.name));
            }
        }
        for (i, heard) in used.heard.iter().enumerate() {
            let event = page.event(heard.event);
            if !component.sends.contains(&heard.event) || used.heard[..i].iter().any(|h| h.event == heard.event) {
                self.fail(format!("{} doesn't send {}, or is heard twice", component.name, event.name));
            }
            let gives: Vec<Option<Type>> = event.parameters.iter().map(|(_, ty)| Some(ty.clone())).collect();
            self.action(&event.name, &heard.action, &gives);
        }
        for event in component.sends.iter().filter(|id| !used.heard.iter().any(|heard| heard.event == **id)) {
            self.sends(*event);
        }
        let is_of_what_is_inside = |modifier: &Modifier| matches!(modifier, Modifier::Environment { .. });
        if used.modifiers.iter().all(is_of_what_is_inside) {
            return self.modifiers("", &used.modifiers, &Ties::default());
        }
        match self.roots(used.component, &mut HashMap::new()) {
            Some(roots) => {
                let outside = self.declared.clone();
                for (root, ty) in roots {
                    self.declared.clone_from(&outside);
                    self.modifiers(root, &used.modifiers, &shown(ty));
                }
            }
            None => self.fail(format!("{} has no single view, and takes no modifiers", component.name)),
        }
    }

    fn modifiers(&mut self, view: &str, modifiers: &[Modifier], shown: &Ties) {
        let mut set: Vec<(Property, Option<String>)> = Vec::new();
        for modifier in modifiers {
            let (Modifier::BuiltIn { name, given, .. } | Modifier::On { name, given, .. }) = modifier else { continue };
            let written: Vec<&str> = given.iter().map(|given| given.name).collect();
            let of = match table::repeats(name) {
                Repeats::Always => continue,
                Repeats::Never => None,
                Repeats::With(label) => {
                    given.iter().find(|given| given.name == label).map(|g| format!("{:?}", g.value))
                }
            };
            for one in table::sets(name, &written) {
                let one = (one.property, of.clone());
                if set.contains(&one) {
                    self.fail(format!("{view} has {} {} twice", one.0.of, one.0.part).replace("  ", " "));
                }
                set.push(one);
            }
        }
        for modifier in modifiers {
            match modifier {
                Modifier::BuiltIn { name, given, block, .. } => {
                    self.modifier(view, name, given, block.as_ref().map_or(Held::Nothing, Held::Views), shown);
                }
                Modifier::On { name, given, action, .. } => {
                    self.modifier(view, name, given, Held::Runs(action), shown);
                }
                Modifier::Extern { modifier, given, .. } => {
                    self.external(*modifier, &[CodeKind::Modifier], given);
                }
                Modifier::Environment { values, .. } => {
                    self.once("a view's environment", values.iter().map(|(name, _)| self.page.environment_name(*name)));
                    for (name, value) in values {
                        let ty = match name {
                            EnvironmentName::Declared(id) => &self.page.environment(*id).ty,
                            EnvironmentName::Own(name) => return self.fail(format!("a view sets env.{name}")),
                        };
                        self.goes("a view's environment", value, ty);
                    }
                }
            }
        }
    }

    fn modifier(&mut self, view: &str, name: &str, given: &[Given], held: Held, shown: &Ties) {
        match table::modifier(name) {
            Some(entry) if entry.fits(view) => {
                let on = entry.forms.iter().any(|form| form.fits(view)).then_some(view);
                let mut arguments = entry.forms.iter().flat_map(|form| form.arguments);
                let is_generic = |ty: &Type| matches!(ty, Type::Generic(_));
                let takes_its_own = arguments.any(|argument| argument.accepts().iter().any(is_generic));
                let ties = if takes_its_own { Ties::default() } else { shown.clone() };
                self.built_in(name, on, entry.forms, entry.states, given, held, ties);
            }
            _ => self.fail(format!("{view} takes no {name}")),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn built_in(
        &mut self,
        name: &str,
        on: Option<&str>,
        forms: &[Form],
        states: &[&str],
        given: &[Given],
        held: Held,
        ties: Ties,
    ) {
        self.once(name, given.iter().map(|given| given.name));
        let mut types = Vec::new();
        for given in given {
            types.push(match &given.value {
                Value::Expr(e) => {
                    self.expr(e);
                    Some(e.ty.clone())
                }
                Value::Binding(target) => self.target(target),
            });
        }
        let has_shape = |form: &&Form| {
            let is_known = |given: &Given| form.argument(given.name).is_some() || states.contains(&given.name);
            let is_given = |a: &Argument| a.default != Default::Needed || given.iter().any(|g| g.name == a.name);
            let holds = match held {
                Held::Nothing => None,
                Held::Views(_) => Some(Holds::Views),
                Held::Runs(_) => Some(Holds::Actions),
            };
            let is_right_block = match (&form.block, holds) {
                (Some(block), Some(holds)) => block.holds == holds,
                (Some(block), None) => !block.needed,
                (None, holds) => holds.is_none(),
            };
            on.is_none_or(|view| form.fits(view))
                && given.iter().all(is_known)
                && form.arguments.iter().all(is_given)
                && is_right_block
        };
        let mut problem = None;
        let mut found = None;
        for form in forms.iter().filter(has_shape) {
            match self.typed(name, form, given, &types, ties.clone()) {
                Ok(ties) => {
                    found = Some((form, ties));
                    break;
                }
                Err(message) => problem = problem.or(Some(message)),
            }
        }
        let (gives, only, ties) = match &found {
            Some((form, ties)) => {
                (form.block.map_or(&[][..], |b| b.gives), form.block.map_or(&[][..], |b| b.only), ties)
            }
            None => {
                self.fail(problem.unwrap_or_else(|| format!("no form of {name} takes what it is given")));
                (&[][..], &[][..], &ties)
            }
        };
        let gives: Vec<Option<Type>> = match found {
            Some(_) => gives.iter().map(|(_, ty)| ties.filled(&Type::read(ty).unwrap())).collect(),
            None => vec![None; 9],
        };
        match held {
            Held::Nothing => {}
            Held::Runs(action) => self.action(name, action, &gives),
            Held::Views(block) => {
                self.names(name, &block.names, &gives);
                self.inside(|v| {
                    block.names.iter().for_each(|id| v.declare(*id, &[LocalKind::Given]));
                    if !only.is_empty() {
                        v.holds_only(name, &block.views, only, ties.filled(&Type::Generic("T".into())).as_ref());
                    }
                    v.views(&block.views);
                });
            }
        }
    }

    fn typed(
        &self,
        name: &str,
        form: &Form,
        given: &[Given],
        types: &[Option<Type>],
        mut ties: Ties,
    ) -> Result<Ties, String> {
        let argument = |given: &Given| form.argument(given.name).unwrap_or(&form.arguments[0]);
        let mut chosen = Vec::new();
        for (given, ty) in given.iter().zip(types) {
            let Some(ty) = ty else { continue };
            let wanted = choose(&mut ties, ty, &argument(given).accepts());
            let problem = || format!("{name}: {} is {}", given.name, self.page.written(ty));
            chosen.push((given, ty, wanted.ok_or_else(problem)?));
        }
        for (given, ty, wanted) in chosen {
            let wanted = ties.filled(&wanted).unwrap_or(wanted);
            let is_bound = matches!(given.value, Value::Binding(_));
            let is_right = match argument(given).binding {
                table::Binding::Never => !is_bound,
                table::Binding::Either => true,
                table::Binding::Always => is_bound,
            };
            if !is_right {
                return Err(format!("{name}: {} is a $ that it can't be, or isn't one", given.name));
            }
            if !ty.fits(&wanted) || is_bound && *ty != wanted {
                return Err(format!(
                    "{name}: {} is {}, not {}",
                    given.name,
                    self.page.written(ty),
                    self.page.written(&wanted)
                ));
            }
        }
        Ok(ties)
    }

    fn names(&mut self, of: &str, names: &[LocalId], gives: &[Option<Type>]) {
        if names.len() > gives.len() {
            self.fail(format!("{of} gives less"));
        }
        for (id, ty) in names.iter().zip(gives) {
            let local = self.page.local(*id);
            if ty.as_ref().is_some_and(|ty| *ty != local.ty) {
                self.fail(format!("{of} gives no {}: {}", local.name, self.written(&local.ty)));
            }
        }
    }

    fn is_bare_enum(&self, ty: &Type) -> bool {
        let Type::Declared(id) = ty else { return false };
        matches!(&self.page.declared(*id).shape, Shape::Enum(cases) if cases.iter().all(|case| case.holds.is_none()))
    }

    fn holds_only(&mut self, name: &str, views: &[View], only: &[&str], chosen: Option<&Type>) {
        for view in views {
            match view {
                View::BuiltIn(BuiltIn { name: "Option", given, .. }) if only.contains(&"Option") => {
                    let value = given.iter().find(|given| given.name == "value");
                    if let (Some(Given { value: Value::Expr(e), .. }), Some(chosen)) = (value, chosen) {
                        self.takes("an Option", e, chosen);
                    }
                }
                View::BuiltIn(view) if !only.contains(&view.name) => {
                    self.fail(format!("{name} holds no {}", view.name));
                }
                View::If(branch) => {
                    self.holds_only(name, &branch.then, only, chosen);
                    self.holds_only(name, &branch.otherwise, only, chosen);
                }
                View::For { each, .. } => self.holds_only(name, &each.body, only, chosen),
                View::Switch(switch) => {
                    let bodies = switch.cases.iter().map(|case| &case.body).chain(&switch.otherwise);
                    bodies.for_each(|views| self.holds_only(name, views, only, chosen));
                }
                _ => {}
            }
        }
    }

    fn by_place(&mut self, name: &str, wanted: &[Wanted], given: &[Option<&Expr>]) -> Ties {
        if wanted.len() != given.len() {
            self.fail(format!("{name} has other parameters"));
        }
        given.iter().flatten().for_each(|e| self.expr(e));
        let mut ties = Ties::default();
        let mut chosen = Vec::new();
        for (wanted, e) in wanted.iter().zip(given) {
            match e {
                Some(e) => match choose(&mut ties, &e.ty, &wanted.types) {
                    Some(ty) => chosen.push((&wanted.name, *e, ty)),
                    None => self.fail(format!("{name}: {} is {}", wanted.name, self.written(&e.ty))),
                },
                None if !wanted.needed => {}
                None => self.fail(format!("{name}: {} isn't given", wanted.name)),
            }
        }
        for (argument, e, wanted) in chosen {
            let wanted = ties.filled(&wanted).unwrap_or(wanted);
            if !e.ty.fits(&wanted) {
                let (found, wanted) = (self.written(&e.ty), self.written(&wanted));
                self.fail(format!("{name}: {argument} is {found}, not {wanted}"));
            }
        }
        ties
    }

    fn external(&mut self, id: ExternId, kinds: &[CodeKind], given: &[Option<Expr>]) -> Type {
        let external = self.page.external(id);
        if !kinds.contains(&external.kind) {
            self.fail(format!("{} is no {}", external.path(), kinds[0].word()));
        }
        let parameters = external.parameters.iter();
        let wanted: Vec<Wanted> = parameters.map(|p| Wanted::new(&p.name, &p.ty, p.default.as_ref())).collect();
        self.by_place(&external.path(), &wanted, &given.iter().map(Option::as_ref).collect::<Vec<_>>());
        external.result.clone().unwrap_or(Type::Nil)
    }

    fn call_function(&mut self, id: FunctionId, given: &[Option<Expr>]) -> Type {
        let page = self.page;
        let function = page.function(id);
        if function.of.is_some() && function.of != self.component {
            self.fail(format!("{} belongs to another component", function.name));
        }
        let parameters = function.parameters.iter().map(|p| (page.local(p.local), p.default.as_ref()));
        let wanted: Vec<Wanted> =
            parameters.map(|(local, default)| Wanted::new(&local.name, &local.ty, default)).collect();
        let ties = self.by_place(&function.name, &wanted, &given.iter().map(Option::as_ref).collect::<Vec<_>>());
        ties.filled(&function.result).unwrap_or_else(|| function.result.clone())
    }

    fn call(&mut self, what: Called, given: &[Option<Expr>], stands: Stands) -> Type {
        let page = self.page;
        match what {
            Called::BuiltIn { name, form } => {
                let entry = table::function(name);
                let found = entry.and_then(|entry| Some((entry.kind, entry.forms.get(form)?)));
                let is_right = |(kind, form): &(Kind, &Form)| match stands {
                    Stands::AfterFrom => *kind == Kind::Source && !form.at_once,
                    _ if form.at_once => self.runs_once,
                    Stands::InAnExpression => *kind == Kind::Function,
                    Stands::Alone => matches!(kind, Kind::Action | Kind::Function),
                };
                let Some((_, form)) = found.filter(is_right) else {
                    self.fail(format!("there is no {name} of form {form} here"));
                    return Type::Wrong;
                };
                let mut wanted: Vec<Wanted> = Vec::new();
                for (i, argument) in form.arguments.iter().enumerate() {
                    let count = if argument.many { given.len().saturating_sub(i) } else { 1 };
                    wanted.extend((0..count).map(|_| Wanted {
                        name: argument.name.into(),
                        types: argument.accepts().to_vec(),
                        needed: argument.default == Default::Needed,
                    }));
                }
                let mut given: Vec<Option<&Expr>> = given.iter().map(Option::as_ref).collect();
                given.resize(given.len().max(wanted.len()), None);
                let ties = self.by_place(name, &wanted, &given);
                if name == "l10n" {
                    self.app_text(&given);
                }
                if form.result.is_empty() {
                    return Type::Nil;
                }
                ties.filled(&Type::read(form.result).unwrap()).unwrap_or(Type::Wrong)
            }
            Called::Function(id) => {
                let function = page.function(id);
                let is_action = matches!(function.body, FunctionBody::Actions(_));
                let is_used = self.acts && !function.waits && function.result != Type::Nil;
                if is_action && stands != Stands::Alone && !is_used || stands == Stands::AfterFrom {
                    self.fail(format!("{} is an action", function.name));
                }
                self.call_function(id, given)
            }
            Called::Extern(id) => {
                let kinds: &[CodeKind] = match stands {
                    Stands::InAnExpression => &[CodeKind::Function],
                    Stands::Alone => &[CodeKind::Action, CodeKind::Function],
                    Stands::AfterFrom => &[CodeKind::Source],
                };
                self.external(id, kinds, given)
            }
            Called::Local(id) => {
                self.visible(id);
                let local = page.local(id);
                let Type::Function(from, to) = &local.ty else {
                    self.fail(format!("{} is no function", local.name));
                    return Type::Wrong;
                };
                let wanted: Vec<Wanted> = from.iter().map(|ty| Wanted::new(&local.name, ty, None)).collect();
                self.by_place(&local.name, &wanted, &given.iter().map(Option::as_ref).collect::<Vec<_>>());
                (**to).clone()
            }
        }
    }

    fn app_text(&mut self, given: &[Option<&Expr>]) {
        let Some(Some(Expr { kind: ExprKind::Text(key), .. })) = given.first() else { return };
        let is_plural = given.get(1).is_some_and(Option::is_some);
        let values = given.iter().skip(2).flatten().count();
        let is_told = |text: &AppText| text.key == *key && text.is_plural == is_plural && text.values == values;
        if !self.page.texts.iter().any(is_told) {
            self.fail(format!("the text {key} isn't in the page's list"));
        }
    }

    fn visible(&mut self, id: LocalId) {
        if !self.scope.contains(&id) {
            self.fail(format!("{} isn't known here", self.page.local(id).name));
        }
    }

    fn branch<T>(&mut self, branch: &If<T>, check: impl Fn(&mut Self, &[T])) {
        self.inside(|v| {
            if branch.conditions.is_empty() {
                v.fail("an if without a condition");
            }
            for condition in &branch.conditions {
                match condition {
                    Condition::Is(e) => v.goes("a condition", e, &Type::Bool),
                    Condition::Has(one) => {
                        let ty = v.page.local(one.local).ty.clone();
                        v.expr(&one.value);
                        if one.value.ty != Type::optional(ty) {
                            v.fail(format!("if let {} is {}", v.page.local(one.local).name, v.written(&one.value.ty)));
                        }
                        v.declare(one.local, &[LocalKind::Let]);
                    }
                }
            }
            check(v, &branch.then);
        });
        check(self, &branch.otherwise);
    }

    fn each<T>(&mut self, each: &For<T>, check: impl Fn(&mut Self, &[T])) {
        let page = self.page;
        self.goes("a list", &each.list, &Type::list(page.local(each.item).ty.clone()));
        self.inside(|v| {
            v.declare(each.item, &[LocalKind::Item]);
            if let Some(index) = each.index {
                v.declare(index, &[LocalKind::Index]);
                if page.local(index).ty != Type::Int {
                    v.fail(format!("{} counts nothing", page.local(index).name));
                }
            }
            each.key.iter().for_each(|key| v.expr(key));
            check(v, &each.body);
        });
    }

    fn switch<B>(&mut self, switch: &Switch<B>, check: impl Fn(&mut Self, &B)) {
        self.expr(&switch.value);
        let page = self.page;
        let cases = match &switch.value.ty {
            Type::Declared(id) => match &page.declared(*id).shape {
                Shape::Enum(cases) => cases.as_slice(),
                Shape::Record(_) => &[],
            },
            _ => &[],
        };
        if cases.is_empty() {
            self.fail(format!("{} has no cases", self.written(&switch.value.ty)));
        }
        let patterns = || switch.cases.iter().flat_map(|case| &case.patterns);
        self.once("a switch", patterns().map(|pattern| pattern.case.as_str()));
        for case in &switch.cases {
            self.inside(|v| {
                for pattern in &case.patterns {
                    let known = cases.iter().find(|case| case.name == pattern.case);
                    if known.is_none() {
                        v.fail(format!("there is no case {}", pattern.case));
                    }
                    let Some(local) = pattern.holds else { continue };
                    v.declare(local, &[LocalKind::Let]);
                    if known.and_then(|case| case.holds.as_ref()) != Some(&page.local(local).ty)
                        || case.patterns.len() > 1
                    {
                        v.fail(format!("{} gives no {}", pattern.case, page.local(local).name));
                    }
                }
                check(v, &case.body);
            });
        }
        match &switch.otherwise {
            Some(body) => check(self, body),
            None => {
                for case in cases.iter().filter(|case| !patterns().any(|pattern| pattern.case == case.name)) {
                    self.fail(format!("{} is missing in a switch", case.name));
                }
            }
        }
    }

    fn field(&self, of: &Type, name: &str) -> Option<Type> {
        match of {
            Type::Declared(id) => match &self.page.declared(*id).shape {
                Shape::Record(fields) => fields.iter().find(|field| field.name == name).map(|field| field.ty.clone()),
                Shape::Enum(_) => None,
            },
            of => of.field(name),
        }
    }

    fn type_at(&self, target: &Target) -> Option<Type> {
        let first = self.page.local(target.local).ty.clone();
        target.steps.iter().try_fold(first, |ty, step| match (ty, step) {
            (ty, Step::Field(name)) => self.field(&ty, name),
            (Type::List(of), Step::Index(_)) | (Type::Dictionary(of), Step::Key(_)) => Some(*of),
            _ => None,
        })
    }

    fn target(&mut self, target: &Target) -> Option<Type> {
        let local = self.page.local(target.local);
        self.visible(target.local);
        if !matches!(local.kind, LocalKind::State | LocalKind::Binding | LocalKind::Var) {
            self.fail(format!("{} can't change", local.name));
        }
        for step in &target.steps {
            match step {
                Step::Field(_) => {}
                Step::Index(at) => self.goes("an index", at, &Type::Int),
                Step::Key(at) => self.goes("a key", at, &Type::String),
            }
        }
        if target.steps.iter().rev().skip(1).any(|step| matches!(step, Step::Key(_))) {
            self.fail(format!("a value of {} that may be missing changes", local.name));
        }
        let ty = self.type_at(target);
        if ty.is_none() {
            self.fail(format!("{} has no such part", local.name));
        }
        ty
    }

    fn bound(&mut self, what: &str, target: &Target, wanted: &Type) {
        if matches!(target.steps.last(), Some(Step::Key(_))) && !matches!(wanted, Type::Optional(_)) {
            self.fail(format!("{what} may be missing"));
        }
        if let Some(ty) = self.target(target).filter(|ty| ty != wanted) {
            self.fail(format!("{what} is ${}, not ${}", self.written(&ty), self.written(wanted)));
        }
    }

    fn keeps(&mut self, into: Option<&Target>, given: Option<&Type>) {
        let Some(target) = into else { return };
        let Some(given) = given else { return self.fail("nothing is given to keep") };
        let local = self.page.local(target.local);
        let is_new = matches!(local.kind, LocalKind::Let | LocalKind::Var)
            && target.steps.is_empty()
            && !self.declared.contains(&target.local);
        let ty = if is_new {
            self.declare(target.local, &[LocalKind::Let, LocalKind::Var]);
            Some(local.ty.clone())
        } else {
            self.target(target)
        };
        if ty.is_some_and(|ty| !given.fits(&ty)) {
            self.fail(format!("{} can't keep {}", local.name, self.written(given)));
        }
    }

    fn apart(&mut self, statements: &[Statement]) {
        let (result, waits) = (std::mem::replace(&mut self.result, Type::Nil), self.waits);
        self.statements(statements);
        (self.result, self.waits) = (result, waits);
    }

    fn statements(&mut self, statements: &[Statement]) {
        let outside = (self.runs_once, self.acts);
        (self.runs_once, self.acts) = (true, true);
        self.inside(|v| statements.iter().for_each(|statement| v.statement(statement)));
        (self.runs_once, self.acts) = outside;
    }

    fn statement(&mut self, statement: &Statement) {
        let page = self.page;
        match statement {
            Statement::Let(one) => self.one_let(one),
            Statement::Change { target, how, .. } => {
                let Some(ty) = self.target(target) else { return };
                let item = if let Type::List(of) = &ty { Some((**of).clone()) } else { None };
                let name = &page.local(target.local).name;
                if !matches!(how, Change::Set(_)) && matches!(target.steps.last(), Some(Step::Key(_))) {
                    self.fail(format!("a list in {name} that may be missing changes"));
                }
                if !matches!(how, Change::Set(_)) && item.is_none() {
                    return self.fail(format!("{name} is no list"));
                }
                let item = item.unwrap_or(Type::Wrong);
                match how {
                    Change::Set(value) => self.goes(name, value, &ty),
                    Change::Append(value) => self.goes(name, value, &item),
                    Change::Insert { value, at } => {
                        self.goes(name, value, &item);
                        self.goes("an index", at, &Type::Int);
                    }
                    Change::Remove { at } => self.goes("an index", at, &Type::Int),
                    Change::Move { from, before } => {
                        self.goes("an index", from, &Type::Int);
                        self.goes("an index", before, &Type::Int);
                    }
                }
            }
            Statement::Call(call) => {
                if !matches!(call.kind, ExprKind::Call { .. }) {
                    self.fail("a statement that does nothing");
                }
                if let ExprKind::Call { what: Called::Function(id), .. } = &call.kind
                    && self.page.function(*id).waits
                {
                    self.waits = true;
                    if self.page.function(*id).result != Type::Nil {
                        self.fail(format!("{} is called without `await`", self.page.function(*id).name));
                    }
                }
                self.stands(call, Stands::Alone);
            }
            Statement::Emit { event, given, .. } => {
                self.sends(*event);
                let is_declared = |id: ComponentId| page.component(id).events.contains(event);
                let is_unknown = self.component.is_some_and(|id| !is_declared(id));
                let event = page.event(*event);
                if is_unknown {
                    self.fail(format!("{} is sent, and not declared", event.name));
                }
                let wanted: Vec<Wanted> =
                    event.parameters.iter().map(|(name, ty)| Wanted::new(name, ty, None)).collect();
                self.by_place(&event.name, &wanted, &given.iter().map(Some).collect::<Vec<_>>());
            }
            Statement::Animate { curve, body, .. } => {
                self.goes("a curve", curve, &Type::Curve);
                self.statements(body);
            }
            Statement::Timer { seconds, body, into, .. } => {
                self.goes("a time", seconds, &Type::Number);
                self.apart(body);
                self.keeps(into.as_ref(), Some(&Type::BuiltIn("Timer")));
            }
            Statement::Await { what, timeout, into, .. } => {
                self.waits = true;
                let given = self.awaited(what);
                for seconds in timeout.iter().filter(|seconds| seconds.kind != ExprKind::Nil) {
                    self.goes("a time", seconds, &Type::Number);
                }
                self.keeps(into.as_ref(), Some(&given).filter(|ty| **ty != Type::Nil));
            }
            Statement::If(branch) => self.branch(branch, |v, body| v.statements(body)),
            Statement::For(each) => self.each(each, |v, body| v.statements(body)),
            Statement::Switch(switch) => self.switch(switch, |v, body| v.statements(body)),
            Statement::Try { body, error, catch, .. } => {
                self.statements(body);
                self.inside(|v| {
                    if let Some(error) = *error {
                        v.declare(error, &[LocalKind::Given]);
                        if page.local(error).ty != Type::String {
                            v.fail(format!("{} is no text", page.local(error).name));
                        }
                    }
                    v.statements(catch);
                });
            }
            Statement::Return { value, .. } => match (value, self.result.clone()) {
                (None, Type::Nil) => {}
                (Some(value), result) if result != Type::Nil => self.goes("the result", value, &result),
                _ => self.fail("a return with a value too many, or without one"),
            },
        }
    }

    fn awaited(&mut self, what: &Awaited) -> Type {
        match what {
            Awaited::Extern { function, given } => self.external(*function, &[CodeKind::Async], given),
            Awaited::Function { function, given } => {
                if !self.page.function(*function).waits {
                    self.fail(format!("{} never waits", self.page.function(*function).name));
                }
                self.call_function(*function, given)
            }
            Awaited::Sleep(seconds) => {
                self.goes("a time", seconds, &Type::Number);
                Type::Nil
            }
            Awaited::All(all) | Awaited::Race(all) => {
                let is_right = |one: &Awaited| matches!(one, Awaited::Extern { .. } | Awaited::Sleep(_));
                if !(2..=8).contains(&all.len()) || !all.iter().all(is_right) {
                    self.fail("only two to eight of the app's functions and sleeps are waited for together");
                }
                let types: Vec<Type> = all.iter().map(|one| self.awaited(one)).collect();
                let Some(answer) = Type::together(&types) else {
                    self.fail("what is waited for together gives several types");
                    return Type::Wrong;
                };
                if matches!(what, Awaited::All(_)) && answer != Type::Nil { Type::list(answer) } else { answer }
            }
        }
    }

    fn goes(&mut self, what: &str, e: &Expr, wanted: &Type) {
        self.expr(e);
        self.takes(what, e, wanted);
    }

    fn takes(&mut self, what: &str, e: &Expr, wanted: &Type) {
        if !e.ty.fits(wanted) {
            self.fail(format!("{what} is {}, not {}", self.written(&e.ty), self.written(wanted)));
        }
    }

    fn stands(&mut self, e: &Expr, stands: Stands) {
        match &e.kind {
            ExprKind::Call { what, given } => {
                let ty = self.call(*what, given, stands);
                self.is("a call", e, Some(ty));
            }
            ExprKind::Widen(of) if stands == Stands::AfterFrom => {
                self.stands(of, stands);
                self.is("what is widened", e, of.ty.widened(&e.ty));
            }
            _ if stands == Stands::AfterFrom => self.fail("a state comes from no source"),
            _ => self.expr(e),
        }
    }

    fn is(&mut self, what: &str, e: &Expr, ty: Option<Type>) {
        let Some(ty) = ty else { return self.fail(format!("{what} has no type")) };
        if ty != e.ty && ty != Type::Wrong {
            self.fail(format!("{what} is {}, and says {}", self.written(&ty), self.written(&e.ty)));
        }
    }

    fn expr(&mut self, e: &Expr) {
        let page = self.page;
        if e.kind != ExprKind::Nil {
            self.settled("an expression", &e.ty);
        }
        match &e.kind {
            ExprKind::Nil => {
                if !matches!(e.ty, Type::Nil | Type::Optional(_)) {
                    self.fail(format!("nil is {}", self.written(&e.ty)));
                }
            }
            ExprKind::Bool(_) => self.is("true or false", e, Some(Type::Bool)),
            ExprKind::Int(_) => self.is("a whole number", e, Some(Type::Int)),
            ExprKind::Number(_) => self.is("a number", e, Some(Type::Number)),
            ExprKind::Percent(_) => self.is("a percentage", e, Some(Type::Percent)),
            ExprKind::Pixels(_) => self.is("a length", e, Some(Type::Px)),
            ExprKind::Color(_) => self.is("a color", e, Some(Type::Color)),
            ExprKind::Text(_) => self.is("a text", e, Some(Type::String)),
            ExprKind::Join(all) => {
                all.iter().for_each(|e| self.expr(e));
                self.is("a text", e, Some(Type::String));
            }
            ExprKind::App { kind, .. } => self.is("a name of the app's", e, Type::named(kind.word())),
            ExprKind::Constant(id) => self.is("a constant", e, Some(page.constant(*id).value.ty.clone())),
            ExprKind::Environment(EnvironmentName::Own(name)) => {
                let value = table::environment(name);
                self.is(&format!("env.{name}"), e, value.and_then(|value| Type::read(value.ty)));
            }
            ExprKind::Environment(EnvironmentName::Declared(id)) => {
                self.is("an environment value", e, Some(page.environment(*id).ty.clone()));
            }
            ExprKind::Local(id) => {
                self.visible(*id);
                self.is(&page.local(*id).name, e, Some(page.local(*id).ty.clone()));
            }
            ExprKind::List(all) => {
                let Type::List(of) = &e.ty else { return self.fail("a list of no type") };
                all.iter().for_each(|e| self.goes("an item", e, of));
            }
            ExprKind::Dictionary(items) => {
                let Type::Dictionary(of) = &e.ty else { return self.fail("a dictionary of no type") };
                for (key, value) in items {
                    self.goes("a key", key, &Type::String);
                    self.goes("a value", value, of);
                }
            }
            ExprKind::Record(values) => {
                let Type::Declared(id) = e.ty else { return self.fail("a record of no type") };
                let Shape::Record(fields) = &page.declared(id).shape else { return self.fail("no record") };
                if fields.len() != values.len() {
                    self.fail(format!("{} needs all its fields", page.declared(id).name));
                }
                fields.iter().zip(values).for_each(|(field, value)| self.goes(&field.name, value, &field.ty));
            }
            ExprKind::Copy { of, changes } => {
                self.expr(of);
                self.is("a copy", e, Some(of.ty.clone()));
                self.once("a copy", changes.iter().map(|(name, _)| name.as_str()));
                for (name, value) in changes {
                    match self.field(&of.ty, name) {
                        Some(ty) => self.goes(name, value, &ty),
                        None => self.fail(format!("there is no field {name}")),
                    }
                }
            }
            ExprKind::Case { name, holds } => {
                let Type::Declared(id) = e.ty else { return self.fail("a case of no enum") };
                let Shape::Enum(cases) = &page.declared(id).shape else { return self.fail("no enum") };
                match (cases.iter().find(|case| case.name == *name).map(|case| &case.holds), holds) {
                    (Some(Some(ty)), Some(value)) => self.goes(name, value, ty),
                    (Some(None), None) => {}
                    _ => self.fail(format!("{name} isn't written as it is declared")),
                }
            }
            ExprKind::Cases => {
                let of: &Type = if let Type::List(of) = &e.ty { of } else { &e.ty };
                if !self.is_bare_enum(of) {
                    self.fail(format!("{} has no allCases", self.written(of)));
                }
            }
            ExprKind::Make { choice, given } => {
                let shape = table::shape(&self.written(&e.ty));
                let arguments = shape.and_then(|shape| match choice {
                    Some(choice) => shape.choice(choice).map(|choice| choice.arguments),
                    None => Some(shape.fields()).filter(|fields| !fields.is_empty()),
                });
                let Some(arguments) = arguments else { return self.fail(format!("{choice:?} is no value")) };
                let form = Form { on: &[], arguments, block: None, result: "", at_once: false };
                self.built_in(choice.unwrap_or("a value"), None, &[form], &[], given, Held::Nothing, Ties::default());
            }
            ExprKind::Field { of, name, optional } => {
                self.expr(of);
                let ty = match (&of.ty, optional) {
                    (Type::Optional(of), true) => self.field(of, name).map(Type::optional),
                    (_, true) => None,
                    (of, false) => self.field(of, name),
                };
                self.is(&format!("the field {name} of {}", self.written(&of.ty)), e, ty);
            }
            ExprKind::Index { of, at } => {
                self.expr(of);
                self.goes("an index", at, &Type::Int);
                self.is("an item", e, if let Type::List(of) = &of.ty { Some((**of).clone()) } else { None });
            }
            ExprKind::Key { of, at } => {
                self.expr(of);
                self.goes("a key", at, &Type::String);
                let ty = if let Type::Dictionary(of) = &of.ty { Some(Type::optional((**of).clone())) } else { None };
                self.is("a value", e, ty);
            }
            ExprKind::Widen(of) => {
                self.expr(of);
                self.is("what is widened", e, of.ty.widened(&e.ty));
            }
            ExprKind::Unary(op, of) => {
                self.expr(of);
                let is_right = match op {
                    UnaryOp::Not => of.ty == Type::Bool,
                    UnaryOp::Neg => of.ty.is_numeric() || of.ty == Type::Percent,
                };
                self.is(&format!("{op:?}"), e, is_right.then(|| of.ty.clone()));
            }
            ExprKind::Binary(op, a, b) => {
                self.expr(a);
                self.expr(b);
                let what = format!("{} {op:?} {}", self.written(&a.ty), self.written(&b.ty));
                self.is(&what, e, Type::operated(*op, &a.ty, &b.ty));
            }
            ExprKind::Choose { condition, then, otherwise } => {
                self.goes("a condition", condition, &Type::Bool);
                self.goes("a branch", then, &e.ty);
                self.goes("a branch", otherwise, &e.ty);
            }
            ExprKind::Switch(switch) => self.switch(switch, |v, body| v.goes("a case", body, &e.ty)),
            ExprKind::Lambda { names, body } => {
                let Type::Function(from, to) = &e.ty else { return self.fail("a lambda of no type") };
                if !names.iter().map(|id| &page.local(*id).ty).eq(from) {
                    self.fail("a lambda has other parameters");
                }
                self.inside(|v| {
                    names.iter().for_each(|id| v.declare(*id, &[LocalKind::Parameter]));
                    let acts = std::mem::replace(&mut v.acts, false);
                    v.goes("what a lambda gives", body, to);
                    v.acts = acts;
                });
            }
            ExprKind::Call { .. } => self.stands(e, Stands::InAnExpression),
        }
    }

    fn roots(&self, id: ComponentId, known: &mut HashMap<u32, Roots>) -> Roots {
        if let Some(roots) = known.get(&id.0) {
            return roots.clone();
        }
        known.insert(id.0, None);
        let roots = self.roots_of(&self.page.component(id).views, known).filter(|roots| !roots.is_empty());
        known.insert(id.0, roots.clone());
        roots
    }

    fn roots_of(&self, views: &[View], known: &mut HashMap<u32, Roots>) -> Roots {
        let mut of_each = |all: Vec<&Vec<View>>| {
            let mut roots: Vec<Root> = Vec::new();
            for views in all {
                for root in self.roots_of(views, known)? {
                    if !roots.contains(&root) {
                        roots.push(root);
                    }
                }
            }
            Some(roots)
        };
        let mut views = views.iter().filter(|view| !matches!(view, View::Let(_)));
        match (views.next(), views.next()) {
            (None, _) => Some(Vec::new()),
            (Some(View::BuiltIn(view)), None) => Some(vec![(view.name, self.type_shown(view))]),
            (Some(View::Component(used)), None) => self.roots(used.component, known),
            (Some(View::If(branch)), None) => of_each(vec![&branch.then, &branch.otherwise]),
            (Some(View::Switch(switch)), None) => {
                of_each(switch.cases.iter().map(|case| &case.body).chain(&switch.otherwise).collect())
            }
            _ => None,
        }
    }
}

type Root = (&'static str, Option<Type>);
type Roots = Option<Vec<Root>>;

fn shown(ty: Option<Type>) -> Ties {
    let mut ties = Ties::default();
    if let Some(ty) = ty {
        ties.fits(&ty, &Type::Generic("T".into()));
    }
    ties
}

fn choose(ties: &mut Ties, ty: &Type, types: &[Type]) -> Option<Type> {
    let exact = types.iter().find(|wanted| ty.fits(wanted));
    exact.into_iter().chain(types).find_map(|wanted| {
        let mut next = ties.clone();
        next.fits(ty, wanted).then(|| {
            *ties = next;
            wanted.clone()
        })
    })
}

fn generics(ty: &Type) -> Vec<String> {
    match ty {
        Type::Generic(name) => vec![name.clone()],
        Type::List(of) | Type::Dictionary(of) | Type::Optional(of) => generics(of),
        Type::Function(from, to) => from.iter().chain([&**to]).flat_map(generics).collect(),
        _ => Vec::new(),
    }
}

fn is_of_app(ty: &Type) -> bool {
    match ty {
        Type::Generic(_) | Type::Function(..) => false,
        Type::List(of) | Type::Dictionary(of) | Type::Optional(of) => is_of_app(of),
        _ => true,
    }
}

fn is_taken(event: &str) -> bool {
    table::modifier(&table::modifier_of(event)).is_some()
}

fn always_returns(statements: &[Statement]) -> bool {
    statements.iter().any(|statement| match statement {
        Statement::Return { .. } => true,
        Statement::If(branch) => always_returns(&branch.then) && always_returns(&branch.otherwise),
        Statement::Switch(switch) => {
            switch.cases.iter().map(|case| &case.body).chain(&switch.otherwise).all(|body| always_returns(body))
        }
        Statement::Try { body, catch, .. } => always_returns(body) && always_returns(catch),
        Statement::Animate { body, .. } => always_returns(body),
        _ => false,
    })
}
