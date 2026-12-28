use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::super::checked::{self, *};
use super::super::mistake::Mistake;
use super::super::place::Place;
use super::super::syntax::{self as tree, BlockBody, Member, Name};
use super::super::table::{self, Entry, Part, guessed};
use super::super::types::Ties;
use super::ask::Role;
use super::call::{Arg, Candidate, Offered, Stands, Takes, with_their_names};
use super::capitals::warning;
use super::close::{closest, is_one_apart};
use super::convert::{branches, fitted, is_settled};
use super::tell::listed;
use super::walk::{Id, Walk};
use super::world::{Meaning, quoted};
use super::{Checker, Finished};

pub const INNER: [(&str, &str); 2] = [("Span", "`Text`"), ("Option", "`Segments` or `ComboBox`")];

#[derive(Clone)]
pub struct Root {
    pub view: &'static str,
    pub shown: Ties,
    pub within: Option<String>,
    pub is_justified: bool,
}

fn read_in(read: &mut HashSet<LocalId>, visit: impl FnOnce(&mut Walk)) {
    let mut note = |id: Id| {
        if let Id::Local(id) = id {
            read.insert(*id);
        }
    };
    visit(&mut Walk(&mut note));
}

fn justifies(modifiers: &[Modifier]) -> bool {
    modifiers.iter().any(|one| matches!(one, Modifier::BuiltIn { name: "justify", .. }))
}

impl Root {
    fn is_like(&self, other: &Root) -> bool {
        let shown = |root: &Root| root.shown.filled(&Type::Generic("T".into()));
        self.view == other.view && self.within == other.within && shown(self) == shown(other)
    }
}

pub struct Holder {
    shown: String,
    parent: Option<String>,
    only: &'static [&'static str],
}

enum Meant {
    Component(usize),
    BuiltIn(&'static Entry),
}

struct TakenBy {
    form: &'static table::Form,
    given: Vec<Given>,
    ties: Ties,
}

#[derive(Clone)]
pub struct Sent {
    pub event: EventId,
    pub from: Option<Rc<str>>,
    pub place: Place,
}

impl<'a> Checker<'a> {
    pub fn views(&mut self, views: &'a [tree::View]) -> Vec<View> {
        let mark = self.names.open();
        let mut all = Vec::with_capacity(views.len());
        for view in views {
            all.extend(self.view(view));
        }
        self.names.close(mark);
        all
    }

    pub fn views_apart(&mut self, views: &'a [tree::View]) -> Vec<View> {
        let holder = self.holder.take();
        let chosen = self.chosen.take();
        let all = self.views(views);
        (self.holder, self.chosen) = (holder, chosen);
        all
    }

    #[inline(always)]
    fn view(&mut self, view: &'a tree::View) -> Option<View> {
        match view {
            tree::View::Call(call) => self.view_call(call),
            _ => self.view_without_call(view),
        }
    }

    fn view_without_call(&mut self, view: &'a tree::View) -> Option<View> {
        Some(match view {
            tree::View::Call(_) => return None,
            tree::View::If(branch) => View::If(self.branch(branch, |checker, views| checker.views(views))),
            tree::View::For(each) => return self.each_view(each),
            tree::View::Switch(switch) => {
                View::Switch(self.switch(switch, |checker, views: &Vec<_>| checker.views(views)))
            }
            tree::View::Let(one) => View::Let(self.one_let(one)),
            tree::View::Slot(slot) => {
                self.held(&slot.name, "a slot");
                self.slot(slot)
            }
            tree::View::Fill(fill) => {
                let help = "Write it right in the block of a component that has this slot";
                self.error(fill.name.place, format!("Nothing here has a slot {}", quoted(&fill.name.text)), help);
                return None;
            }
            tree::View::Content(place) => {
                self.held(&Name { text: "content".into(), place: *place }, "`content`");
                self.has_content = true;
                View::Content(*place)
            }
        })
    }

    fn each_view(&mut self, each: &'a tree::For<tree::View>) -> Option<View> {
        let mut moved = None;
        let made = self.each(each, |checker, views| checker.views(views));
        let of = self.of_local(made.item).ty.clone();
        let item = &each.item.text;
        let key = match &made.key {
            None if !is_plain_key(&of) => {
                let field = |name: &str| self.has_field(&of, name);
                let key = ["id", "key", "name"].into_iter().find(|name| field(name)).unwrap_or("…");
                let source = self.written(each.list.place).trim();
                let key = if self.is_bare_enum(&of) { item.clone() } else { format!("{item}.{key}") };
                let help = format!("Write `for {item} in {source} key {key} {{ … }}`");
                let message =
                    format!("Each {} needs a key, so that its row stays the same when others come", quoted(item));
                self.error(each.item.place, message, help);
                Type::Wrong
            }
            None => of,
            Some(key) if self.is_key(&key.ty) => key.ty.clone(),
            Some(key) => {
                let message =
                    format!("A key is a text, a number or a case of an enum, not {}", self.told_type(&key.ty));
                let (place, help) = (key.place, format!("Write one that no other {item} has, such as `{item}.id`"));
                self.error(place, message, help);
                Type::Wrong
            }
        };
        let root = Root { view: table::EACH, shown: tied(&key), within: None, is_justified: false };
        for modifier in self.modifiers(&[root], &each.modifiers.iter().collect::<Vec<_>>()) {
            match modifier {
                Modifier::On { name: "onMove", action, .. } => moved = Some(action),
                Modifier::BuiltIn { place, .. }
                | Modifier::On { place, .. }
                | Modifier::Extern { place, .. }
                | Modifier::Environment { place, .. } => {
                    self.error(place, "Only `.onMove` stands after a `for`", "Put it on the views in it");
                }
            }
        }
        Some(View::For { each: made, on_move: moved })
    }

    fn has_field(&self, ty: &Type, name: &str) -> bool {
        let Type::Declared(id) = ty else { return false };
        match &self.world.types[id.0 as usize].shape {
            super::TypeShape::Record(fields) => fields.iter().any(|field| field.name.text == name),
            super::TypeShape::Enum(_) => false,
        }
    }

    pub fn is_key(&self, ty: &Type) -> bool {
        is_plain_key(ty) || self.is_bare_enum(ty)
    }

    fn is_bare_enum(&self, ty: &Type) -> bool {
        let Type::Declared(id) = ty else { return false };
        match &self.world.types[id.0 as usize].shape {
            super::TypeShape::Record(_) => false,
            super::TypeShape::Enum(cases) => cases.iter().all(|(_, holds)| holds.is_none()),
        }
    }

    fn slot(&mut self, slot: &'a tree::Slot) -> View {
        let mut given = Vec::with_capacity(slot.arguments.len());
        for arg in Arg::all(&slot.arguments) {
            match arg.value {
                Offered::Value(e) => {
                    let value = self.expr(e, None);
                    if !is_settled(&value.ty) && value.ty != Type::Wrong {
                        let help = "Give it a `let` with its type first";
                        self.error(value.place, "Nothing says which type this has", help);
                    }
                    given.push(value);
                }
                Offered::Binding(target) => {
                    let help = "Give it the value, and send an event with the new one";
                    self.error(target.place, "A slot hands over values, and no `$`", help);
                }
            }
        }
        if let Some(name) = slot.block.as_ref().and_then(|block| block.names.first()) {
            let help = "Leave out the name: the block is what the slot shows when nobody fills it";
            self.error(name.place, "This block gets nothing", help);
        }
        let otherwise = match slot.block.as_ref().map(|block| &block.body) {
            Some(BlockBody::Views(views)) => self.views_apart(views),
            _ => Vec::new(),
        };
        let gives: Vec<Type> = given.iter().map(|value| value.ty.clone()).collect();
        let needed = slot.block.is_none();
        let number = match self.slots.iter().position(|known| known.name == slot.name.text) {
            Some(number) => {
                let known = &mut self.slots[number];
                known.needed |= needed;
                let is_same =
                    known.gives == gives || gives.contains(&Type::Wrong) || known.gives.contains(&Type::Wrong);
                if !is_same {
                    let message = format!("The slot {} hands over other values elsewhere", quoted(&slot.name.text));
                    self.error(slot.name.place, message, "Give both the same, or rename one of them");
                }
                number
            }
            None => {
                let has = |name: &str| self.slots.iter().any(|known| known.name == name);
                let mistake = warning("a slot", &slot.name.text, slot.name.place, has);
                self.mistakes.extend(mistake);
                self.slots.push(checked::Slot { name: slot.name.text.clone(), gives, needed });
                self.slots.len() - 1
            }
        };
        if needed && self.component == self.opened {
            let name = &slot.name.text;
            let message = format!("Nobody can fill {}, since this component is the page", quoted(name));
            self.error(slot.name.place, message, format!("Write what it shows: `slot {name} {{ … }}`"));
        }
        View::Slot { slot: number, given, otherwise, place: slot.place }
    }

    fn view_call(&mut self, call: &'a tree::ViewCall) -> Option<View> {
        let Some(meant) = self.meant_view(call) else {
            self.asked_unknown(call);
            return None;
        };
        match meant {
            Meant::Component(id) => {
                self.held(&call.name, &quoted(&call.name.text));
                self.used(id, call)
            }
            Meant::BuiltIn(entry) => self.built_in(entry, call),
        }
    }

    fn meant_view(&mut self, call: &'a tree::ViewCall) -> Option<Meant> {
        let name = &call.name;
        self.asked_view(call);
        let meaning = match &call.library {
            None => self.world.meaning(self.file, &name.text),
            Some(library) => match self.world.meaning(self.file, &library.text) {
                Some(Meaning::File(file)) => match self.world.inside(file, &name.text) {
                    Some(meaning) => Some(meaning),
                    None => {
                        self.no_view_in(file, library, name);
                        return None;
                    }
                },
                Some(Meaning::Library(of)) => match self.world.libraries[of].get(name.text.as_str()) {
                    Some(meaning) => Some(*meaning),
                    None => {
                        self.no_view(name);
                        return None;
                    }
                },
                Some(Meaning::Refused) => return None,
                _ => {
                    let message = format!("No file is imported as {}", quoted(&library.text));
                    let help = format!("Write `import {} from \"./….loom\"` at the top", library.text);
                    self.stranger(&library.text, Mistake::error(library.place, message).help(help));
                    return None;
                }
            },
        };
        match meaning {
            Some(Meaning::Component(id)) => Some(Meant::Component(id)),
            Some(Meaning::Refused) => None,
            None if self.names.behind.contains(name.text.as_str()) => None,
            Some(other) if table::view(&name.text).is_none() || call.library.is_some() => {
                let mark = self.mark();
                self.meant(other, &name.text, name.place);
                if self.mark() == mark {
                    let help = "Only views and components stand here";
                    self.error(name.place, format!("{} is no view", quoted(&name.text)), help);
                }
                None
            }
            _ => {
                let known = table::view(&name.text).map(Meant::BuiltIn);
                if known.is_none() {
                    self.no_view(name);
                }
                known
            }
        }
    }

    fn no_view(&mut self, name: &Name) {
        let components = self.world.names_of(self.file, |meaning| matches!(meaning, Meaning::Component(_)));
        let known = table::VIEWS.iter().map(|entry| entry.name);
        let near = closest(&name.text, components.into_iter().chain(known)).map(str::to_owned);
        self.unknown(name.place, Part::View, &name.text, near);
    }

    fn no_view_in(&mut self, file: u32, library: &Name, name: &Name) {
        let known = self.world.scopes[file as usize].own.keys().copied();
        let path = format!("{}.{}", library.text, name.text);
        let mut mistake = Mistake::error(name.place, format!("There is no {}", quoted(&path)));
        if let Some(near) = closest(&name.text, known) {
            mistake = mistake.help(format!("Write `{}.{near}`", library.text));
        }
        self.stranger(&path, mistake);
    }

    fn built_in(&mut self, entry: &'static Entry, call: &'a tree::ViewCall) -> Option<View> {
        let shown = quoted(entry.name);
        self.held(&call.name, &shown);
        let taken = self.taken(entry, call, &shown)?;
        let TakenBy { form, given, ties } = *taken;
        let block = call.block.as_ref().map(|block| self.block_of_views(&shown, form, &ties, block));
        let modifiers = self.modifiers_of(entry, call, &given);
        if entry.name == "Path" {
            self.told_path(&given);
        }
        Some(View::BuiltIn(BuiltIn { name: entry.name, given, block, modifiers, place: call.place }))
    }

    fn taken(&mut self, entry: &'static Entry, call: &'a tree::ViewCall, shown: &str) -> Option<Box<TakenBy>> {
        let candidates = self.forms(entry, call, shown)?;
        let first = &entry.forms[candidates[0].form];
        let args = Arg::all(&call.arguments);
        if call.block.is_some() && self.told_beside_block(entry, shown, &candidates, &args) {
            return Some(Box::new(TakenBy { form: first, given: Vec::new(), ties: Ties::default() }));
        }
        let matched = self.matched(shown, candidates, &args, Ties::default(), call.name.place);
        Some(Box::new(match matched {
            Some(matched) => {
                let form = &entry.forms[matched.form];
                TakenBy { form, given: with_their_names(form, matched.given), ties: matched.ties }
            }
            None => TakenBy { form: first, given: Vec::new(), ties: Ties::default() },
        }))
    }

    fn told_beside_block(&mut self, entry: &Entry, shown: &str, candidates: &[Candidate], args: &[Arg]) -> bool {
        let takes_nothing = candidates.iter().all(|one| one.takes.is_empty());
        let is_without = |form: &table::Form| form.block.is_none() && !form.arguments.is_empty();
        let Some(arg) = args.first().filter(|_| takes_nothing && entry.forms.iter().any(is_without)) else {
            return false;
        };
        let help = "Leave out the block, or show this in it";
        self.error(arg.place(), format!("With a block of views, {shown} takes nothing else"), help);
        true
    }

    fn forms(&mut self, entry: &'static Entry, call: &tree::ViewCall, shown: &str) -> Option<Vec<Candidate<'static>>> {
        let fits = |block: &Option<table::Block>| match block {
            Some(block) => !block.needed || call.block.is_some(),
            None => call.block.is_none(),
        };
        let forms: Vec<usize> = (0..entry.forms.len()).filter(|form| fits(&entry.forms[*form].block)).collect();
        if forms.is_empty() {
            let (message, help) = match &call.block {
                Some(_) => (format!("{shown} holds no views"), "Put them beside it, or into a stack".to_owned()),
                None => (format!("{shown} needs a block with views"), format!("Write `{}(…) {{ … }}`", entry.name)),
            };
            self.error(call.name.place, message, help);
            return None;
        }
        let candidates = forms.iter().map(|form| {
            let mut takes = Takes::all(&entry.forms[*form]);
            if let ("Option", Some(chosen)) = (entry.name, &self.chosen) {
                takes[0].types = vec![chosen.clone()];
            }
            Candidate { form: *form, takes }
        });
        Some(candidates.collect())
    }

    fn block_of_views(&mut self, shown: &str, form: &table::Form, ties: &Ties, block: &'a tree::Block) -> Block {
        let BlockBody::Views(views) = &block.body else { return Block { names: Vec::new(), views: Vec::new() } };
        let only = form.block.map_or(&[][..], |block| block.only);
        let gives = gives_of(form, ties);
        let outer = std::mem::replace(&mut self.chosen, chosen_in(only, ties));
        let block = self.block(shown, &block.names, &gives, |checker| checker.views_in(shown, views, only));
        self.chosen = outer;
        block
    }

    fn modifiers_of(&mut self, entry: &Entry, call: &'a tree::ViewCall, given: &[Given]) -> Vec<Modifier> {
        let ty = given.first().map(|first| match &first.value {
            Value::Expr(e) => e.ty.clone(),
            Value::Binding(target) => self.type_at(target),
        });
        let mut others: Vec<&tree::Modifier> = call.modifiers.iter().collect();
        let shown = ty.as_ref().map(tied).unwrap_or_default();
        let root = Root { view: entry.name, shown, within: None, is_justified: false };
        let mut modifiers = self.surroundings(call, std::slice::from_ref(&root), &mut others);
        modifiers.extend(self.modifiers(&[root], &others));
        modifiers
    }

    fn told_path(&mut self, given: &[Given]) {
        let Some(Given { value: Value::Expr(e), .. }) = given.first() else { return };
        for one in branches(e) {
            if let ExprKind::Text(data) = &one.kind
                && let Some((sign, at)) = super::path::odd_sign(data.as_str())
            {
                let what = sign.map_or("the end".to_owned(), |sign| quoted(&sign.to_string()));
                let message = format!("This isn't a path: {what} can't stand at character {at}");
                self.fail(Mistake::error(one.place, message));
            }
        }
    }

    fn type_at(&self, target: &Target) -> Type {
        let mut ty = self.of_local(target.local).ty.clone();
        for step in &target.steps {
            ty = match (ty, step) {
                (Type::Declared(id), Step::Field(name)) => match &self.world.types[id.0 as usize].shape {
                    super::TypeShape::Record(fields) => {
                        let field = fields.iter().find(|field| field.name.text == *name);
                        field.map_or(Type::Wrong, |field| field.ty.clone())
                    }
                    super::TypeShape::Enum(_) => Type::Wrong,
                },
                (ty, Step::Field(name)) => ty.field(name).unwrap_or(Type::Wrong),
                (Type::List(of) | Type::Dictionary(of), _) => *of,
                _ => Type::Wrong,
            };
        }
        ty
    }

    pub fn views_in(&mut self, shown: &str, views: &'a [tree::View], only: &'static [&'static str]) -> Vec<View> {
        let is_laid_out_outside = shown == "`Group`";
        let parent = if is_laid_out_outside { self.parent().map(str::to_owned) } else { Some(shown.to_owned()) };
        let holder = Some(Holder { shown: shown.to_owned(), parent, only });
        let outside = std::mem::replace(&mut self.holder, holder);
        let all = self.views(views);
        self.holder = outside;
        all
    }

    pub fn parent(&self) -> Option<&str> {
        self.holder.as_ref()?.parent.as_deref()
    }

    pub fn held_only(&self) -> &'static [&'static str] {
        self.holder.as_ref().map_or(&[], |holder| holder.only)
    }

    fn held(&mut self, name: &Name, what: &str) {
        let only = self.holder.as_ref().map_or(&[][..], |holder| holder.only);
        let view = table::view(&name.text).map(|_| name.text.as_str()).filter(|view| what == quoted(view));
        if let (Some(holder), false) = (&self.holder, only.is_empty() || view.is_some_and(|name| only.contains(&name)))
        {
            let first = only[0];
            let help = format!("Put it into {} `{first}`", if first == "Option" { "an" } else { "a" });
            let message = format!("{} holds only {}, and no {what}", holder.shown, listed(only.iter().copied()));
            self.error(name.place, message, help);
        }
        let inner = INNER.iter().find(|(inner, _)| Some(*inner) == view && only.is_empty());
        if let Some((inner, parents)) = inner {
            let help = if *inner == "Span" { "Write `Text(…)`" } else { "Put it into one" };
            self.error(name.place, format!("`{inner}` stands only inside {parents}"), help);
        }
    }

    fn used(&mut self, id: usize, call: &'a tree::ViewCall) -> Option<View> {
        self.too_deep(id, call);
        let given = self.given_to(id, call);
        let finished = self.finished[id].as_ref();
        let known = finished.map(|finished| finished.component.slots.clone()).unwrap_or_default();
        let mut slots: Vec<Option<Block>> = known.iter().map(|_| None).collect();
        let outside = (self.holder.take(), self.chosen.take());
        let content = match call.block.as_ref().map(|block| &block.body) {
            Some(BlockBody::Views(views)) => self.filled(id, views, &known, &mut slots),
            _ => Vec::new(),
        };
        (self.holder, self.chosen) = outside;
        self.told_slots(id, call, &known, &slots);
        let (heard, mut others) = self.heard(id, call);
        let finished = self.finished[id].as_ref().filter(|_| self.ask.is_some());
        let roots = finished.and_then(|finished| finished.roots.clone()).unwrap_or_default();
        let mut modifiers = self.surroundings(call, &roots, &mut others);
        modifiers.extend(self.outer(id, &others));
        let component = ComponentId(id as u32);
        Some(View::Component(Use { component, given, content, slots, modifiers, heard, place: call.place }))
    }

    fn given_to(&mut self, id: usize, call: &'a tree::ViewCall) -> Vec<Option<Value>> {
        let item = &self.world.components[id];
        let shown = quoted(&item.tree.name.text);
        let candidate = Candidate { form: 0, takes: Takes::parameters(&item.parameters) };
        let args = Arg::all(&call.arguments);
        let matched = self.matched(&shown, vec![candidate], &args, Ties::default(), call.name.place);
        let mut given: Vec<Option<Value>> = item.parameters.iter().map(|_| None).collect();
        for (at, value) in matched.into_iter().flat_map(|matched| matched.given) {
            given[at] = Some(value);
        }
        given
    }

    fn told_slots(&mut self, id: usize, call: &tree::ViewCall, known: &[checked::Slot], slots: &[Option<Block>]) {
        let of = self.world.components[id].tree.name.text.as_str();
        if let Some(name) = call.block.as_ref().and_then(|block| block.names.first()) {
            let help = "A slot can, such as `row: { item => … }`";
            self.error(name.place, format!("The block of {} gets nothing", quoted(of)), help);
        }
        let is_other = |view: &tree::View| match view {
            tree::View::Fill(fill) => !known.iter().any(|slot| slot.name == fill.name.text),
            _ => false,
        };
        if let Some(tree::Block { body: BlockBody::Views(views), .. }) = &call.block
            && views.iter().any(is_other)
        {
            return;
        }
        for (slot, _) in known.iter().zip(slots).filter(|(slot, block)| slot.needed && block.is_none()) {
            let help = format!("Write `{}: {{ … }}` in its block", slot.name);
            self.error(call.name.place, format!("{of} needs its slot {}", quoted(&slot.name)), help);
        }
    }

    fn too_deep(&mut self, id: usize, call: &tree::ViewCall) {
        if self.circles.contains(&(call.name.place.file, call.name.place.start)) {
            self.refuse(call.name.place, "a component inside itself");
            return;
        }
        if Some(id) == self.opened
            || !self.reached.contains(&id)
            || !self.component.is_some_and(|c| self.reached.contains(&c))
        {
            return;
        }
        for member in &self.world.components[id].tree.members {
            if let Member::State(state) = member
                && self.stateful.insert(id)
            {
                self.refuse(state.name.place, "state in a component");
            }
        }
    }

    fn filled(
        &mut self,
        id: usize,
        views: &'a [tree::View],
        known: &[checked::Slot],
        slots: &mut [Option<Block>],
    ) -> Vec<View> {
        let mark = self.names.open();
        let mut content = Vec::new();
        for view in views {
            self.asked_slot(id, view, known);
            match view {
                tree::View::Fill(fill) => self.fill(id, fill, known, slots, &content),
                tree::View::Slot(slot) if known.iter().any(|known| known.name == slot.name.text) => {
                    self.declares_instead(id, &slot.name);
                    content.extend(self.view(view));
                }
                _ => content.extend(self.view(view)),
            }
        }
        self.names.close(mark);
        self.told_content(id, views, known);
        content
    }

    fn declares_instead(&mut self, id: usize, name: &Name) {
        let of = self.world.components[id].tree.name.text.as_str();
        let own = self.component.map_or("this one", |id| &self.world.components[id].tree.name.text);
        let message = format!("This declares a slot of {own}'s, and doesn't fill {of}'s");
        self.fail(Mistake::warning(name.place, message).help(format!("Write `{}: {{ … }}`", name.text)));
    }

    fn told_content(&mut self, id: usize, views: &[tree::View], slots: &[checked::Slot]) {
        let of = self.world.components[id].tree.name.text.as_str();
        let is_shown = self.finished[id].as_ref().is_none_or(|finished| finished.has_content);
        let mut content = views.iter().filter(|view| match view {
            tree::View::Fill(_) | tree::View::Let(_) => false,
            tree::View::Slot(slot) => !slots.iter().any(|known| known.name == slot.name.text),
            _ => true,
        });
        if let (Some(first), false) = (content.next(), is_shown) {
            let message = format!("{of} doesn't show this, since it has no `content`");
            let mistake = Mistake::warning(first.place(), message);
            self.fail(mistake.help(format!("Write `content` in {of} where it belongs")));
        }
    }

    fn add_lets_it_reads(&mut self, block: &mut Block, beside: &[View]) {
        let lets = beside.iter().filter_map(|view| if let View::Let(one) = view { Some(one) } else { None });
        let mut lets = lets.peekable();
        if lets.peek().is_none() {
            return;
        }
        let mut read = HashSet::new();
        read_in(&mut read, |walk| walk.views(&mut block.views));
        for one in lets.rev() {
            if !read.contains(&one.local) {
                continue;
            }
            let mut own = one.clone();
            read_in(&mut read, |walk| walk.expr(&mut own.value));
            self.fresh(&mut own.value);
            own.local = self.same_again(one.local);
            Walk(&mut |id| match id {
                Id::Local(id) if *id == one.local => *id = own.local,
                _ => {}
            })
            .views(&mut block.views);
            block.views.insert(0, View::Let(own));
        }
    }

    fn fill(
        &mut self,
        id: usize,
        fill: &'a tree::Fill,
        known: &[checked::Slot],
        slots: &mut [Option<Block>],
        beside: &[View],
    ) {
        let number = known.iter().position(|slot| slot.name == fill.name.text);
        let gives: Vec<Option<Type>> = match number {
            Some(number) => known[number].gives.iter().cloned().map(Some).collect(),
            None => fill.block.names.iter().map(|_| None).collect(),
        };
        let BlockBody::Views(views) = &fill.block.body else { return };
        let shown = quoted(&fill.name.text);
        let mut block = self.block(&shown, &fill.block.names, &gives, |checker| checker.views(views));
        self.add_lets_it_reads(&mut block, beside);
        match number.map(|number| &mut slots[number]) {
            Some(slot @ None) => *slot = Some(block),
            Some(_) => self.error(fill.name.place, format!("{shown} is filled twice"), "Put both into one block"),
            None => self.no_slot(id, &fill.name, known),
        }
    }

    fn no_slot(&mut self, id: usize, name: &Name, known: &[checked::Slot]) {
        if self.finished[id].is_none() {
            return;
        }
        let of = self.world.components[id].tree.name.text.as_str();
        let names = known.iter().map(|slot| slot.name.as_str());
        let help = match closest(&name.text, names.clone()) {
            Some(near) => format!("It has {}", quoted(near)),
            None if known.is_empty() => format!("Write `slot {}` in {of}", name.text),
            None => format!("It has {}", listed(names)),
        };
        let mistake = Mistake::error(name.place, format!("{of} has no slot {}", quoted(&name.text))).help(help);
        self.stranger(&format!("{of} slot {}", name.text), mistake);
    }

    fn heard(&mut self, id: usize, call: &'a tree::ViewCall) -> (Vec<Heard>, Vec<&'a tree::Modifier>) {
        let of = self.world.components[id].tree.name.text.as_str();
        let sends: Vec<EventId> = match &self.finished[id] {
            Some(finished) => finished.component.sends.clone(),
            None => self.world.components[id].events.iter().map(|(_, id)| *id).collect(),
        };
        let mut names: Vec<(Rc<str>, EventId)> = Vec::with_capacity(sends.len());
        for event in sends {
            let told = &self.world.events[event.0 as usize];
            let with = &self.heard_with[event.0 as usize];
            let modifier = with.modifier.clone();
            if with.is_taken {
                let own = self.world.components[id].events.iter().find(|(_, own)| *own == event);
                let declared = own.map_or(told.place, |(name, _)| name.place);
                if declared.file == 0 && self.opened.is_some_and(|opened| opened != id) {
                    continue;
                }
                let message = format!(
                    "{of} sends {} to the app, and {} already, so {of} can't be used here",
                    quoted(&told.name),
                    in_place(&modifier)
                );
                let help = format!("Rename the event in {of}, such as `picked`");
                let mistake = Mistake::error(call.name.place, message).help(help);
                self.fail(mistake.note(declared, "It is declared here"));
            } else {
                names.push((modifier, event));
            }
        }
        self.asked_event(&call.modifiers, &names);
        let mut heard: Vec<Heard> = Vec::new();
        let mut others = Vec::new();
        for modifier in &call.modifiers {
            let name = modifier.name.text.as_str();
            let event = names.iter().find(|(known, _)| **known == *name).map(|(_, event)| *event);
            let Some(event) = event else {
                let is_known = table::modifier(name).is_some() || self.world.meaning(self.file, name).is_some();
                let word = name.strip_prefix("on").filter(|rest| rest.starts_with(char::is_uppercase));
                let near = closest(name, names.iter().map(|(name, _)| &**name));
                if let (false, Some(word), Some(finished)) = (is_known, word, &self.finished[id]) {
                    let fits = |entry: &Entry| {
                        let mut roots = finished.roots.iter().flatten().peekable();
                        roots.peek().is_some() && roots.all(|root| entry.fits(root.view))
                    };
                    let is_near = |entry: &&Entry| is_one_apart(name, entry.name) && fits(entry);
                    let meant = table::MODIFIERS.iter().find(is_near).map(|entry| entry.name.to_owned());
                    self.asked_inside(&modifier.arguments, modifier.block.as_ref());
                    if near.is_none() && (meant.is_some() || guessed(Part::Modifier, name).is_some()) {
                        self.unknown(modifier.name.place, Part::Modifier, name, meant);
                        continue;
                    }
                    let mut letters = word.chars();
                    let first = letters.next().into_iter().flat_map(char::to_lowercase);
                    let event: String = first.chain(letters).collect();
                    let help = match near {
                        Some(near) => format!("It has `.{near}`"),
                        None if names.is_empty() => format!("Write `event {event}(…)` in {of}, and send it"),
                        None => {
                            let all: Vec<String> = names.iter().map(|(name, _)| format!(".{name}")).collect();
                            format!("It has {}", listed(all.iter().map(String::as_str)))
                        }
                    };
                    let message = format!("{of} sends no event {}", quoted(&event));
                    self.stranger(&format!("{of} {event}"), Mistake::error(modifier.name.place, message).help(help));
                } else {
                    others.push(modifier);
                }
                continue;
            };
            let told = &self.world.events[event.0 as usize];
            if let Some(first) = heard.iter().find(|heard| heard.event == event) {
                let message = format!("{of}'s {} is heard twice here", quoted(&told.name));
                let first = first.place;
                self.fail(Mistake::error(modifier.name.place, message).note(first, "It is heard here first"));
            }
            let shown = format!("`.{name}`");
            let (overlap, args) = self.overlapping(true, &modifier.arguments);
            self.asked_overlap(&modifier.arguments);
            if let Some(arg) = args.first() {
                let help = "Leave it out";
                self.error(arg.place(), format!("{shown} takes only `exclusive:` or `latest:`"), help);
            }
            let Some(tree::Block { names, body: BlockBody::Actions(statements), .. }) = &modifier.block else {
                let help = format!("Write `.{name} {{ … }}`");
                self.error(modifier.name.place, format!("{shown} needs a block that says what to do"), help);
                continue;
            };
            let gives: Vec<Option<Type>> = told.parameters.iter().map(|(_, ty)| Some(ty.clone())).collect();
            let (names, body) = self.with_names(&shown, names, &gives, |checker| checker.apart(statements));
            heard.push(Heard { event, action: Action { names, overlap, body }, place: modifier.place });
        }
        let from: Rc<str> = of.into();
        for (_, event) in names {
            if !heard.iter().any(|heard| heard.event == event) {
                self.sends.push(Sent { event, from: Some(from.clone()), place: call.name.place });
            }
        }
        (heard, others)
    }

    fn outer(&mut self, id: usize, others: &[&'a tree::Modifier]) -> Vec<Modifier> {
        let Some(first) = others.first() else { return Vec::new() };
        let of = self.world.components[id].tree.name.text.as_str();
        let Some(finished) = &self.finished[id] else { return Vec::new() };
        if finished.is_in_circle {
            return Vec::new();
        }
        let Some(roots) = finished.roots.clone() else {
            let has_views = !finished.component.views.is_empty();
            let what = if has_views { "several views" } else { "no view" };
            let message = format!("{of} shows {what}, so a modifier has none to go to");
            let help = format!("Put a `VStack` around it, here or in {of}");
            self.error(first.name.place, message, help);
            return Vec::new();
        };
        self.modifiers(&roots, others)
    }

    fn roots(&self, views: &[View], of: &str) -> Option<Vec<Root>> {
        let roots = self.roots_of(views, of)?;
        (!roots.is_empty()).then_some(roots)
    }

    fn roots_of(&self, views: &[View], of: &str) -> Option<Vec<Root>> {
        let each = |all: Vec<&Vec<View>>| {
            let all = all.into_iter().map(|views| self.roots_of(views, of));
            let mut roots: Vec<Root> = Vec::new();
            for root in all.collect::<Option<Vec<_>>>()?.into_iter().flatten() {
                match roots.iter_mut().find(|known| known.is_like(&root)) {
                    Some(known) => known.is_justified |= root.is_justified,
                    None => roots.push(root),
                }
            }
            Some(roots)
        };
        let mut views = views.iter().filter(|view| !matches!(view, View::Let(_)));
        match (views.next(), views.next()) {
            (None, _) => Some(Vec::new()),
            (Some(View::BuiltIn(view)), None) => {
                let shown = view.given.first().map(|first| match &first.value {
                    Value::Expr(e) => tied(&e.ty),
                    Value::Binding(target) => tied(&self.type_at(target)),
                });
                let within = Some(of.to_owned());
                let is_justified = justifies(&view.modifiers);
                Some(vec![Root { view: view.name, shown: shown.unwrap_or_default(), within, is_justified }])
            }
            (Some(View::Component(used)), None) => {
                let finished = self.finished[used.component.0 as usize].as_ref()?;
                let mut roots = finished.roots.clone()?;
                roots.iter_mut().for_each(|root| root.is_justified |= justifies(&used.modifiers));
                Some(roots)
            }
            (Some(View::If(branch)), None) => each(vec![&branch.then, &branch.otherwise]),
            (Some(View::Switch(switch)), None) => {
                each(switch.cases.iter().map(|case| &case.body).chain(&switch.otherwise).collect())
            }
            _ => None,
        }
    }

    pub fn component(&mut self, id: usize) -> Finished {
        let item = &self.world.components[id];
        let component = item.tree;
        let file = component.name.place.file;
        self.stand(file, None);
        let defaults = self.parameter_defaults(&item.parameters);
        let parameters = self.members[id].parameters.clone().into_iter().zip(defaults);
        let parameters = parameters.map(|(local, default)| Parameter { local, default }).collect();
        self.stand(file, Some(id));
        self.slots = Vec::new();
        self.sends = Vec::new();
        self.has_content = false;
        let mut states = Vec::new();
        let mut lets: Vec<(usize, Let)> = Vec::new();
        let mut handlers: Vec<Handler> = Vec::new();
        for (i, member) in component.members.iter().enumerate() {
            let (local, value) = (self.members[id].of[i], self.members[id].values[i].take());
            match member {
                Member::State(state) => {
                    let (Some(local), Some(first)) = (local, value) else { continue };
                    let source = state.source.as_ref().and_then(|source| self.source(state, source, local));
                    states.push(State { local, first, source });
                }
                Member::Let(_) => {
                    let (Some(local), Some(value)) = (local, value) else { continue };
                    lets.push((i, Let { local, value }));
                }
                Member::On(handler) => {
                    if let Some(handler) = self.handler(id, handler, &handlers) {
                        handlers.push(handler);
                    }
                }
                _ => {}
            }
        }
        let views = self.views(&component.views);
        let sends = self.all_sends(id);
        let roots = self.roots(&views, &component.name.text);
        let made = Component {
            name: component.name.text.clone(),
            parameters,
            events: item.events.iter().map(|(_, id)| *id).collect(),
            sends,
            slots: std::mem::take(&mut self.slots),
            states,
            lets: self.lets_in_order(id, lets),
            handlers,
            views,
            place: component.place,
        };
        let is_in_circle = self.uses(id).iter().any(|(_, place)| self.circles.contains(place));
        Finished { component: made, roots, has_content: self.has_content, is_in_circle }
    }

    fn all_sends(&mut self, id: usize) -> Vec<EventId> {
        let item = &self.world.components[id];
        let name = &item.tree.name.text;
        let mut all: Vec<Sent> = Vec::new();
        let mut known: HashMap<Rc<str>, usize> = HashMap::new();
        for (declared, event) in &item.events {
            known.entry(self.heard_with[event.0 as usize].modifier.clone()).or_insert(all.len());
            all.push(Sent { event: *event, from: None, place: declared.place });
        }
        for sent in std::mem::take(&mut self.sends) {
            let event = &self.world.events[sent.event.0 as usize];
            let modifier = self.heard_with[sent.event.0 as usize].modifier.clone();
            let Some(first) = known.get(&modifier).map(|first| &all[*first]) else {
                known.insert(modifier, all.len());
                all.push(sent);
                continue;
            };
            if first.event == sent.event {
                self.sent.insert((id, sent.event.0));
                continue;
            }
            let other = &self.world.events[first.event.0 as usize];
            let told = |event: &Event| {
                let given = event.parameters.iter().map(|(name, ty)| format!("{name}: {}", self.world.written(ty)));
                format!("`{}({})`", event.name, given.collect::<Vec<_>>().join(", "))
            };
            let from = |sent: &Sent| sent.from.clone().unwrap_or_else(|| "itself".into());
            let message = format!(
                "{name} would send two events called {}: {} from {}, and {} from {}",
                quoted(&event.name),
                told(other),
                from(first),
                told(event),
                from(&sent)
            );
            let mistake = Mistake::error(sent.place, message).help("Hear one of them here, or rename it");
            let mistake = mistake.note(other.place, "One is declared here").note(event.place, "The other one is here");
            self.fail(mistake);
        }
        for (declared, event) in &item.events {
            if !self.sent.contains(&(id, event.0)) {
                let message = format!("{name} never sends {}", quoted(&declared.text));
                self.unsent.push(Mistake::warning(declared.place, message));
            }
        }
        if self.opened == Some(id) {
            all.iter().for_each(|sent| self.told_link(sent));
            self.told_beside_public(id, &all);
        }
        all.into_iter().map(|sent| sent.event).collect()
    }

    fn told_beside_public(&mut self, id: usize, all: &[Sent]) {
        let public = |id: &usize| Some(self.world.functions[*id].tree).filter(|function| function.public);
        let functions: Vec<_> = self.world.components[id].functions.iter().filter_map(public).collect();
        if functions.is_empty() {
            return;
        }
        let mut sends: HashMap<&str, &Sent> = HashMap::new();
        for sent in all {
            sends.entry(&self.world.events[sent.event.0 as usize].name).or_insert(sent);
        }
        let beside = functions.into_iter().filter_map(|function| {
            let sent = sends.get(function.name.text.as_str())?;
            Some(beside_public(&function.name, sent))
        });
        let beside: Vec<Mistake> = beside.collect();
        beside.into_iter().for_each(|mistake| self.fail(mistake));
    }

    fn told_link(&mut self, sent: &Sent) {
        let event = &self.world.events[sent.event.0 as usize];
        let is_right = matches!(event.parameters.as_slice(), [(name, Type::String)] if name == "url");
        if event.name != "link" || is_right {
            return;
        }
        let message = "The app already gets `link(url: string)` for a click on a link in a text, so `link` can't \
                       mean anything else";
        let help = "Choose another name, such as `picked`, or write `event link(url: string)`";
        let mistake = Mistake::error(sent.place, message).help(help);
        self.fail(if sent.from.is_some() { mistake.note(event.place, "It is declared here") } else { mistake });
    }

    fn source(&mut self, state: &'a tree::State, source: &'a tree::Expr, local: LocalId) -> Option<Expr> {
        if self.ask.is_some() && self.asked_call(source, Role::From) {
            return None;
        }
        let tree::ExprKind::Call { of, arguments } = &source.kind else {
            let help = format!("Write `let {} = …` for a value that is worked out", state.name.text);
            self.error(source.place, "After `from` stands a call of a source", help);
            return None;
        };
        let value = self.call(of, arguments, None, Stands::AfterFrom, source.place);
        let ty = self.of_local(local).ty.clone();
        let mut value = value;
        if value.ty == Type::Wrong {
            return None;
        }
        if !matches!(value.kind, ExprKind::Call { what: Called::Extern(_) | Called::BuiltIn { .. }, .. }) {
            let shown = quoted(self.written(of.place).trim());
            self.error(source.place, format!("{shown} is no source"), "Write `let` for a value that is worked out");
            return None;
        }
        if !fitted(&mut value, &ty) {
            let name = &state.name.text;
            let written = self.world.written(&value.ty);
            let first = self.written(state.first.place).trim();
            let source = self.written(source.place).trim();
            let fits = value.ty.is_numeric() && ty.is_numeric() || ty.fits(&value.ty);
            let first = if state.once { format!("once({first})") } else { first.to_owned() };
            let before = self.mistakes.len();
            self.mismatch(&format!("{} takes", quoted(name)), &value, &[ty]);
            if let Some(told) = self.mistakes.get_mut(before) {
                told.help = fits.then(|| format!("Write `state {name}: {written} = {first} from {source}`"));
            }
            return None;
        }
        Some(value)
    }

    fn handler(&mut self, id: usize, handler: &'a tree::Handler, others: &[Handler]) -> Option<Handler> {
        let (of, names) = match &handler.hears {
            tree::Hears::Change { of, names } => (of, names),
            tree::Hears::Start => {
                self.refuse(handler.place, "on start");
                return None;
            }
            tree::Hears::Stop => {
                if self.world.waits_in(&handler.body, self.file, id) {
                    let message = "`on stop()` can't wait: what runs in it is gone right after it";
                    self.fail(Mistake::error(handler.place, message));
                } else {
                    self.refuse(handler.place, "on stop");
                }
                return None;
            }
            tree::Hears::Event { name, names } => {
                let given: Vec<&str> = names.iter().map(|name| name.text.as_str()).collect();
                let given = match given.len() {
                    0 => String::new(),
                    1 => format!("{} => ", given[0]),
                    _ => format!("({}) => ", given.join(", ")),
                };
                let modifier = table::modifier_of(&name.text);
                let of = self
                    .world
                    .components
                    .iter()
                    .find(|item| item.events.iter().any(|(event, _)| event.text == name.text));
                let of = of.map_or("Row", |item| item.tree.name.text.as_str());
                let help = format!("Write `{of}(…).{modifier} {{ {given}… }}`");
                self.error(name.place, "A component hears another one's event where it uses it", help);
                return None;
            }
        };
        let value = self.expr(of, None);
        if value.ty == Type::Wrong {
            return None;
        }
        let members = &self.members[id];
        let has_source = |local: LocalId| {
            let member = members.of.iter().position(|of| *of == Some(local));
            member.is_some_and(|member| match &self.world.components[id].tree.members[member] {
                Member::State(state) => state.source.is_some(),
                _ => false,
            })
        };
        let ExprKind::Local(local) = value.kind else {
            self.refuse(handler.place, "on change");
            return None;
        };
        if !has_source(local) {
            self.refuse(handler.place, "on change");
            return None;
        }
        let hears = Hears::Source(local);
        if let Some(first) = others.iter().find(|other| other.hears == hears) {
            let name = quoted(&self.of_local(local).name);
            let twice = Mistake::error(handler.place, format!("A change of {name} is heard twice"));
            self.fail(twice.help("Put both into one block").note(first.place, "It is heard here first"));
        }
        let gives = [Some(value.ty.clone()), Some(value.ty)];
        let names = names.as_ref().map_or(&[][..], |names| names.as_slice());
        let (names, body) = self.with_names("`on change`", names, &gives, |checker| checker.apart(&handler.body));
        let action = Action { names, overlap: handler.overlap, body };
        Some(Handler { hears, action, place: handler.place })
    }

    pub fn in_order(&mut self) -> Vec<usize> {
        let count = self.world.components.len();
        let uses: Vec<Vec<(usize, (u32, u32))>> = (0..count).map(|id| self.uses(id)).collect();
        let mut state = vec![0u8; count];
        let mut order = Vec::with_capacity(count);
        let starts = self.opened.into_iter().chain(0..count);
        for (i, start) in starts.enumerate() {
            let mut open = vec![(start, 0)];
            if state[start] != 0 {
                continue;
            }
            state[start] = 1;
            while let Some((id, next)) = open.last_mut() {
                let id = *id;
                let Some((used, place)) = uses[id].get(*next).copied() else {
                    state[id] = 2;
                    order.push(id);
                    open.pop();
                    continue;
                };
                *next += 1;
                match state[used] {
                    0 => {
                        state[used] = 1;
                        open.push((used, 0));
                    }
                    1 => drop(self.circles.insert(place)),
                    _ => {}
                }
            }
            if i == 0 && self.opened.is_some() {
                self.reached = order.iter().copied().collect();
            }
        }
        order
    }

    pub fn uses(&self, id: usize) -> Vec<(usize, (u32, u32))> {
        let component = self.world.components[id].tree;
        let file = component.name.place.file;
        let mut uses = Vec::new();
        for_every_view(&component.views, |view| {
            let tree::View::Call(call) = view else { return };
            let meaning = match &call.library {
                None => self.world.meaning(file, &call.name.text),
                Some(library) => match self.world.meaning(file, &library.text) {
                    Some(Meaning::File(of)) => self.world.inside(of, &call.name.text),
                    _ => None,
                },
            };
            if let Some(Meaning::Component(used)) = meaning {
                uses.push((used, (file, call.name.place.start)));
            }
        });
        uses.sort_by_key(|(_, place)| *place);
        uses
    }

    pub fn taken_events(&mut self) {
        for (id, item) in self.world.components.iter().enumerate() {
            let file = item.tree.name.place.file;
            if Some(id) == self.opened || file != 0 || self.opened.is_none() {
                continue;
            }
            for (name, _) in &item.events {
                let modifier = table::modifier_of(&name.text);
                if table::modifier(&modifier).is_some() {
                    let shown = quoted(&name.text);
                    let message =
                        format!("{} already, so only the page can declare an event {shown}", every(&modifier));
                    self.error(name.place, message, "Choose another name, such as `picked`");
                }
            }
        }
    }
}

pub fn for_every_view<'a>(views: &'a [tree::View], mut told: impl FnMut(&'a tree::View)) {
    let mut open: Vec<&tree::View> = views.iter().collect();
    while let Some(view) = open.pop() {
        told(view);
        match view {
            tree::View::Call(call) => {
                let blocks = call.modifiers.iter().filter_map(|modifier| modifier.block.as_ref());
                for block in blocks.chain(&call.block) {
                    if let BlockBody::Views(views) = &block.body {
                        open.extend(views);
                    }
                }
            }
            tree::View::If(branch) => {
                open.extend(&branch.then);
                open.extend(branch.otherwise.iter().flat_map(|otherwise| &otherwise.body));
            }
            tree::View::For(each) => open.extend(&each.body),
            tree::View::Switch(switch) => {
                open.extend(switch.cases.iter().flat_map(|case| &case.body));
                open.extend(switch.otherwise.iter().flat_map(|otherwise| &otherwise.body));
            }
            tree::View::Slot(tree::Slot { block: Some(tree::Block { body: BlockBody::Views(views), .. }), .. })
            | tree::View::Fill(tree::Fill { block: tree::Block { body: BlockBody::Views(views), .. }, .. }) => {
                open.extend(views);
            }
            _ => {}
        }
    }
}

fn every(modifier: &str) -> String {
    let is_everywhere = table::modifier(modifier).is_some_and(|entry| entry.fits("VStack"));
    format!("{} `.{modifier}`", if is_everywhere { "Every view has" } else { "Some views have" })
}

fn in_place(modifier: &str) -> String {
    let every = every(modifier);
    every[..1].to_lowercase() + &every[1..]
}

pub fn tied(ty: &Type) -> Ties {
    let mut ties = Ties::default();
    ties.fits(ty, &Type::Generic("T".into()));
    ties
}

fn gives_of(form: &table::Form, ties: &Ties) -> Vec<Option<Type>> {
    let gives = form.block.map_or(&[][..], |block| block.gives);
    gives.iter().map(|(_, ty)| Type::read(ty).and_then(|ty| ties.filled(&ty))).collect()
}

fn chosen_in(only: &[&str], ties: &Ties) -> Option<Type> {
    only.contains(&"Option").then(|| ties.filled(&Type::Generic("T".into())).unwrap_or(Type::Wrong))
}

fn beside_public(name: &Name, sent: &Sent) -> Mistake {
    let shown = quoted(&name.text);
    let Some(from) = &sent.from else {
        let is_first = name.place.start < sent.place.start;
        let (first, second) = if is_first { (name.place, sent.place) } else { (sent.place, name.place) };
        let message = format!("An event and a `public func` can't both be called {shown}");
        return Mistake::error(second, message).help("Rename one of them").note(first, "It is declared here first");
    };
    let message = format!("{from} sends {shown} to the app, and a `public func` has that name");
    let help = "Hear the event here, or rename one of them";
    Mistake::error(sent.place, message).help(help).note(name.place, "It is declared here")
}

fn is_plain_key(ty: &Type) -> bool {
    matches!(ty, Type::String | Type::Int | Type::Number | Type::Wrong)
}
