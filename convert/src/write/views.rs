use loom_compiler::next::place::Place;
use loom_compiler::next::syntax::{
    Argument, ArgumentValue, BinaryOp, Block, BlockBody, Component, Else, Expr, ExprKind, Fill, For, If, Modifier,
    Name, Slot, Statement, View, ViewCall,
};
use loom_page::PropKey;

use super::Writer;
use super::around::falls_back;
use super::decided::Loose;
use super::growing;
use super::lists::{Axis, axis};
use super::make::{self, labelled, made, plain};
use super::modifiers::{as_written, fits_a_group, is_constant, is_infinite, is_nil, word};
use super::names::Holder;
use super::props::{Given, Prop, Props, label_key, parts};
use super::shown::{self, Aside, Call, Shown, Use, Views, may_stretch};
use super::statements::changes_in_views;
use super::twice::Side;
use super::types::own_view;
use super::usual::Usual;
use crate::know::ty::Ty;
use crate::know::{Owner, matched_by, matched_names};
use crate::old::tree::{self, ExprKind as Old, View as Was};
use crate::report::Level;

const NAMES: &[(&str, &str)] = &[
    ("Rect", "Rectangle"),
    ("Scroll", "ScrollView"),
    ("Flow", "Wrap"),
    ("ProgressBar", "Progress"),
    ("SegmentedControl", "Segments"),
    ("LazyVStack", "List"),
    ("LazyGrid", "List"),
    ("LazyVGrid", "List"),
    ("HList", "List"),
    ("LazyHStack", "List"),
    ("Media", "Surface"),
    ("SearchField", "TextField"),
];
const KNOWN: &[&str] = &[
    "VStack",
    "HStack",
    "ZStack",
    "Grid",
    "Wrap",
    "Group",
    "ViewThatFits",
    "Spacer",
    "Divider",
    "Text",
    "Rectangle",
    "Path",
    "Circle",
    "Image",
    "Surface",
    "ScrollView",
    "List",
    "Pager",
    "Button",
    "Toggle",
    "CheckBox",
    "RadioButton",
    "Slider",
    "Progress",
    "Spinner",
    "Segments",
    "ComboBox",
    "TextField",
];

pub const SCROLLS: &str = "a list that scrolls now";

pub fn call(
    name: &str,
    arguments: Vec<Argument>,
    views: Option<Vec<View>>,
    modifiers: Vec<Modifier>,
    place: Place,
) -> View {
    let block = views.map(|views| Block { names: Vec::new(), body: BlockBody::Views(views), place: Place::default() });
    View::Call(ViewCall { library: None, name: make::name(name), arguments, block, modifiers, place })
}

pub fn new_name(old: &str) -> &str {
    NAMES.iter().find(|(known, _)| *known == old).map_or(old, |(_, new)| new)
}

pub fn is_list(old: &str) -> bool {
    new_name(old) == "List"
}

pub(super) fn most(views: &[Was]) -> usize {
    let one = |view: &Was| match view {
        Was::Let(_) => 0,
        Was::For(_) | Was::Content(_) | Was::Slot(_) => 2,
        Was::If(it) => {
            let other = it.otherwise.as_ref().map_or(0, |other| most(&other.body));
            most(&it.then).max(other)
        }
        Was::Call(_) => 1,
    };
    views.iter().map(one).sum()
}

fn held_by_the_given(block: Option<&mut Block>, modifiers: Vec<Modifier>) -> Vec<Modifier> {
    let Some(Block { body: BlockBody::Views(views), .. }) = block else { return modifiers };
    let views = match &mut views[..] {
        [View::Fill(Fill { block: Block { body: BlockBody::Views(views), .. }, .. })] => views,
        _ => views,
    };
    let calls = views.iter_mut().filter_map(|view| match view {
        View::Call(call) => Some(call),
        _ => None,
    });
    let [call] = &mut calls.collect::<Vec<_>>()[..] else { return modifiers };
    let is_new = |modifier: &Modifier| call.modifiers.iter().all(|known| known.name.text != modifier.name.text);
    if !modifiers.iter().all(is_new) {
        return modifiers;
    }
    call.modifiers.extend(modifiers);
    Vec::new()
}

fn given_alone(call: &tree::ViewCall) -> Option<&[Was]> {
    call.views.as_deref().filter(|given| matches!(roots(given)[..], [_]))
}

struct Body {
    root: Option<String>,
    is_one: bool,
    is_hidden: bool,
    loose: Loose,
    is_given: bool,
    is_empty: bool,
    splits: Splits,
    sides: Vec<Side>,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Splits {
    #[default]
    No,
    InTheMiddle,
    AtItsSide,
}

impl Splits {
    fn of(splits: bool, has_a_side: bool) -> Splits {
        match (splits, has_a_side) {
            (false, _) => Splits::No,
            (true, false) => Splits::InTheMiddle,
            (true, true) => Splits::AtItsSide,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Room {
    Own,
    Unknown,
    Sometimes,
    All,
}

impl Room {
    fn or(self, other: Room) -> Room {
        if self == other { self } else { self.max(other).min(Room::Sometimes) }
    }

    fn at_times(self) -> Room {
        self.min(Room::Sometimes)
    }
}

fn is_shape(view: &Was) -> bool {
    match view {
        Was::Let(_) => false,
        Was::For(_) | Was::Content(_) | Was::Slot(_) => true,
        Was::If(it) => it.then.iter().chain(it.otherwise.iter().flat_map(|other| &other.body)).any(is_shape),
        Was::Call(call) => {
            let names = ["Rect", "Rectangle", "Circle", "Path", "Slider", "Progress", "TextField"];
            names.contains(&call.name.text.as_str())
        }
    }
}

fn without_size(view: &Was) -> Option<&tree::ViewCall> {
    let Was::Call(call) = view else { return None };
    if has_no_size(view) {
        return Some(call);
    }
    let is_plain = matches!(call.name.text.as_str(), "Group" | "HStack" | "VStack" | "ZStack");
    call.views.iter().flatten().filter(|_| is_plain).find_map(without_size)
}

fn counts(e: &tree::Expr) -> Option<&tree::Expr> {
    match &e.kind {
        Old::Field { of, name, .. } if name.text == "count" => Some(of),
        Old::Method { of, name, arguments } if name.text == "count" && arguments.is_empty() => Some(of),
        Old::Call { path, arguments } => match (&path[..], &arguments[..]) {
            ([name], [list]) if matches!(name.text.as_str(), "count" | "len") => list.expr(),
            _ => None,
        },
        Old::Joined(pieces) => {
            let mut values = pieces.iter().filter_map(|piece| match piece {
                tree::Piece::Value(e) => Some(e),
                tree::Piece::Text(_) => None,
            });
            values.next().filter(|_| values.next().is_none()).and_then(counts)
        }
        _ => None,
    }
}

fn is_plain_side(align: &Expr) -> bool {
    matches!(&align.kind, ExprKind::Dot(side) if !side.ends_with("Baseline"))
}

fn own_align(props: &Props) -> Option<Expr> {
    let Some(prop) = props.find(PropKey::Align) else { return Some(make::dot("center")) };
    match word(&prop.given)? {
        "top" | "topLeading" | "topTrailing" => Some(make::dot("top")),
        "bottom" | "bottomLeading" | "bottomTrailing" => Some(make::dot("bottom")),
        "leading" | "trailing" | "left" | "right" | "center" | "middle" => Some(make::dot("center")),
        _ => None,
    }
}

fn has_rows_of(views: &[Was], list: &str) -> bool {
    views.iter().any(|view| match view {
        Was::For(it) => as_written(&it.list).is_some_and(|rows| rows == list),
        Was::If(it) => {
            has_rows_of(&it.then, list) || it.otherwise.as_ref().is_some_and(|other| has_rows_of(&other.body, list))
        }
        Was::Call(call) if call.name.text == "Group" => has_rows_of(call.views.as_deref().unwrap_or_default(), list),
        _ => false,
    })
}

fn has_no_size(view: &Was) -> bool {
    let Was::Call(call) = view else { return false };
    let is_size =
        |name: &str| ["frame", "size", "width", "height", "aspect", "aspectRatio", "fillWidth", "grow"].contains(&name);
    let sizes = |modifier: &tree::Modifier| {
        is_size(&modifier.name.text) || (modifier.name.text == "fill" && modifier.arguments.is_empty())
    };
    matches!(call.name.text.as_str(), "Rect" | "Rectangle" | "Circle" | "Path") && !call.modifiers.iter().any(sizes)
}

fn plain_props(call: &tree::ViewCall) -> Props<'_> {
    let mut props = Props::default();
    let is_known = |name: &str| name == "frame" || PropKey::named(name).is_some();
    for argument in &call.arguments {
        if let (Some("alignment" | "align"), Some(e)) = (argument.label.as_ref().map(|it| &*it.text), argument.expr()) {
            props.put(Prop { key: PropKey::Align, given: Given::One(e), place: call.place });
        }
    }
    call.modifiers.iter().flat_map(|modifier| parts(modifier, is_known)).for_each(|part| props.add(part));
    props
}

fn given_stretches(given: &Given) -> bool {
    matches!(given, Given::One(e) if may_stretch(e))
}

fn splits_its_views(button: &tree::ViewCall) -> bool {
    let has_title = button.arguments.iter().any(|argument| argument.label.is_none() && argument.expr().is_some());
    let views = button.views.as_deref().unwrap_or_default();
    button.name.text == "Button" && most(views) + usize::from(has_title && !views.is_empty()) > 1
}

fn splits_its_row(button: &ViewCall) -> Splits {
    let Some(Block { body: BlockBody::Views(views), .. }) = &button.block else { return Splits::No };
    match &views[..] {
        [View::Call(row)] if button.name.text == "Button" && row.name.text == "HStack" => {
            let is_side = |argument: &Argument| argument.label.as_ref().is_some_and(|name| name.text == "alignment");
            Splits::of(true, row.arguments.iter().any(is_side))
        }
        _ => Splits::No,
    }
}

fn is_across(side: &Given) -> bool {
    matches!(word(side), Some("leading" | "trailing" | "left" | "right" | "center" | "middle"))
}

fn fills<'v>(call: &'v tree::ViewCall, slot: &str) -> Option<&'v [Was]> {
    call.views.iter().flatten().find_map(|view| match view {
        Was::Slot(given) if given.name.text == slot => Some(given.views.as_deref().unwrap_or_default()),
        _ => None,
    })
}

fn roots_shown<'v>(views: &'v [Was], call: &tree::ViewCall) -> Vec<&'v Was> {
    let is_given = call.views.iter().flatten().any(|view| !matches!(view, Was::Slot(_) | Was::Let(_)));
    let mut roots = roots(views);
    roots.retain(|view| match view {
        Was::Content(_) => is_given,
        Was::Slot(slot) => {
            let usual = slot.views.as_deref().unwrap_or_default();
            !fills(call, &slot.name.text).unwrap_or(usual).is_empty()
        }
        _ => true,
    });
    roots
}

pub fn roots(views: &[Was]) -> Vec<&Was> {
    views.iter().filter(|view| !matches!(view, Was::Let(_))).collect()
}

impl<'a> Writer<'a> {
    pub fn views(&mut self, views: &'a [Was]) -> Vec<View> {
        views.iter().flat_map(|view| self.view(view)).collect()
    }

    pub fn views_in(&mut self, holder: Holder<'a>, views: &'a [Was]) -> Vec<View> {
        let around = std::mem::replace(&mut self.holder, holder);
        let made = self.views(views);
        self.holder = around;
        made
    }

    fn view(&mut self, view: &'a Was) -> Vec<View> {
        vec![match view {
            Was::Call(call) => return self.view_call(call),
            Was::If(it) => View::If(self.branch(it)),
            Was::For(it) => self.repeat(it),
            Was::Let(local) => {
                let around = std::mem::replace(&mut self.holder, Holder::Other);
                let constant = self.constant(local);
                self.holder = around;
                if self.is_never(&local.value) {
                    self.never.extend(self.know.slot_at(&local.name));
                }
                View::Let(constant)
            }
            Was::Content(place) => View::Content(*place),
            Was::Slot(slot) => {
                let arguments = slot.arguments.iter().map(|e| plain(self.natural(e))).collect();
                let block = slot.views.as_ref().filter(|views| !views.is_empty()).map(|views| {
                    let body = BlockBody::Views(self.views_in(Holder::Unknown, views));
                    Block { names: Vec::new(), body, place: Place::default() }
                });
                View::Slot(Slot { name: slot.name.clone(), arguments, block, place: slot.place })
            }
        }]
    }

    fn branch(&mut self, it: &'a tree::If<Was>) -> If<View> {
        let changed = changes_in_views(&it.then);
        let depth = self.held.len();
        let conditions = self.conditions(&it.condition, &changed);
        let then = self.views(&it.then);
        self.held.truncate(depth);
        let otherwise = it.otherwise.as_ref().map(|other| Else { body: self.views(&other.body), place: other.place });
        If { conditions, then, otherwise, place: it.place }
    }

    fn free_index(&self) -> &'static str {
        let is_free = |name: &&str| {
            let is_near = |file: usize| file == self.file || self.project.sources[file].is_shared;
            !self.know.slots.iter().any(|slot| slot.name == *name && is_near(slot.file))
        };
        ["i", "row", "place", "rowIndex"].into_iter().find(is_free).unwrap_or("madeIndex")
    }

    fn repeat(&mut self, it: &'a tree::For) -> View {
        let ty = self.ty(&it.list);
        let list = match ty.plain() {
            Ty::Int | Ty::Number => {
                let count = self.value(&it.list, &Ty::Int);
                make::function("range", vec![count])
            }
            Ty::Unknown | Ty::Mixed => self.natural(&it.list),
            plain => self.value(&it.list, plain),
        };
        let item = if ty.is_numeric() { Ty::Int } else { ty.element() };
        let is_simple = matches!(item, Ty::Int | Ty::Number | Ty::Text | Ty::Written);
        let mut index = it.index.clone();
        let moves = it.modifiers.iter().any(|modifier| modifier.name.text == "onMove");
        let is_itself = |key: &&tree::Expr| key.name() == Some(it.item.text.as_str());
        let key = match it.key.as_ref().filter(|key| !(is_itself(key) && matches!(item.plain(), Ty::Color | Ty::Image)))
        {
            Some(key) if is_itself(&key) && is_simple => None,
            Some(key) => Some(self.natural(key)),
            None if is_simple && (ty.is_numeric() || !self.know.is_scrolled_by_key(self.file)) => None,
            None => {
                let id = ["id", "key"].into_iter().find(|name| self.has_field(&item, name));
                match id {
                    Some(id) => Some(make::member(make::named(&it.item.text), id)),
                    None => {
                        let name = index.get_or_insert_with(|| make::name(self.free_index())).text.clone();
                        let what = "rows are known by their place here: give a key that stays with the item";
                        self.look(it.place, "a `for` without a key", what);
                        Some(make::named(&name))
                    }
                }
            }
        };
        let was = std::mem::replace(
            &mut self.move_key,
            key.clone().filter(|_| moves).map(|key| renamed_item(key, &it.item.text)),
        );
        let was_moved =
            std::mem::replace(&mut self.moved, moves.then(|| Expr { place: Place::default(), ..list.clone() }));
        let body = self.views(&it.views);
        let mut modifiers = Vec::new();
        for modifier in &it.modifiers {
            let block = modifier.arguments.iter().find_map(|argument| match &argument.value {
                tree::Value::Actions(body, at) => Some((body, *at)),
                tree::Value::Expr(_) => None,
            });
            let Some((action, at)) = block else {
                let what = format!(".{} on a `for`: put it on the rows", modifier.name.text);
                self.ask(modifier.place, "a modifier on a `for`", &what);
                continue;
            };
            let block = self.block(&modifier.name.text, action, at);
            let (name, place) = (modifier.name.clone(), modifier.place);
            modifiers.push(Modifier { name, arguments: Vec::new(), block: Some(block), place });
        }
        self.move_key = was;
        self.moved = was_moved;
        View::For(For { item: it.item.clone(), index, list, key, body, modifiers, place: it.place })
    }

    pub fn has_field(&self, ty: &Ty, name: &str) -> bool {
        let field = self.know.field(ty.plain(), name);
        field != Ty::Unknown && !field.is_optional() && self.know.is_record(ty)
    }

    pub fn component_of(&self, call: &tree::ViewCall) -> Option<(usize, &'a tree::Component)> {
        let project = self.project;
        let at = match &call.file {
            Some(alias) => project.alias(self.file, &alias.text)?,
            None => self.file,
        };
        project.component(at, &call.name.text)
    }

    fn around_of(&self, call: &tree::ViewCall) -> u8 {
        self.whole.around.get(&std::ptr::from_ref(call)).copied().unwrap_or_default()
    }

    fn view_call(&mut self, call: &'a tree::ViewCall) -> Vec<View> {
        match self.component_of(call) {
            Some((file, component)) => self.component_call(file, component, call),
            None => match self.project.converted_view(self.file, call) {
                Some((file, component)) => self.converted_call(file, component, call),
                None => {
                    self.ask_which(call);
                    self.built_in_view(call)
                }
            },
        }
    }

    fn ask_which(&mut self, call: &tree::ViewCall) {
        let own = own_view(&call.name.text);
        if own != call.name.text && self.project.converted_component(self.file, &own).is_some() {
            let what =
                format!("this may be the view {} or the converted {own}: write the one you mean", call.name.text);
            self.ask(call.place, "a name of two views", &what);
        }
    }

    fn filled(&mut self, call: &'a tree::ViewCall) -> Option<Block> {
        let mut views = Vec::new();
        for view in call.views.as_deref().unwrap_or_default() {
            let Was::Slot(slot) = view else {
                views.extend(self.view(view));
                continue;
            };
            let names = slot.arguments.iter().filter_map(|e| match &e.kind {
                Old::Name(name) => Some(Name { text: name.clone(), place: e.place }),
                _ => None,
            });
            let names = names.collect();
            let body = BlockBody::Views(self.views(slot.views.as_deref().unwrap_or_default()));
            let block = Block { names, body, place: Place::default() };
            views.push(View::Fill(Fill { name: slot.name.clone(), block, place: slot.place }));
        }
        (!views.is_empty()).then(|| Block { names: Vec::new(), body: BlockBody::Views(views), place: Place::default() })
    }

    fn converted_call(&mut self, file: usize, component: &'a Component, call: &'a tree::ViewCall) -> Vec<View> {
        let mut arguments = Vec::new();
        let names = component.parameters.iter().map(|parameter| &*parameter.name.text);
        let matched = matched_by(names, &call.arguments);
        for argument in &call.arguments {
            let Some(e) = argument.expr() else { continue };
            let at = matched.iter().position(|given| given.is_some_and(|given| std::ptr::eq(given, argument)));
            let Some(parameter) = at.map(|at| &component.parameters[at]) else {
                self.ask_unknown_argument(e.place, &component.name.text);
                continue;
            };
            let want = self.know.written(file, &parameter.ty, &[]);
            let value = self.argument_value(&component.name.text, &parameter.name.text, parameter.binding, e, &want);
            arguments.push(Argument { label: argument.label.clone(), value });
        }
        arguments.extend(self.needed_states(&component.parameters, &matched));
        let heard = self.heard(&Owner::Component(file, component.name.text.clone()), call.place);
        if falls_back(self.project, file, &component.views, self.around_of(call), 32) {
            let what = format!(
                "{} takes a color or font of its own where none is given, and took the one around it before: give it \
                 one here if they differ",
                component.name.text
            );
            self.ask(call.place, "a value that nil left out", &what);
        }
        let shows_content = Shown::new(Views::New(&component.views), file).is_only_the_given(self.project);
        let body = given_alone(call).filter(|_| shows_content).map(|given| self.body(self.file, given, None, true));
        let body = body.unwrap_or_else(|| self.converted_body(file, component, call));
        self.dressed(call, &component.name.text, arguments, heard, body)
    }

    fn body_of_use(&self, file: usize, component: &tree::Component, call: &tree::ViewCall) -> Body {
        let is_one = |views: &[Was]| matches!(roots(views)[..], [_]);
        if let [Was::Slot(slot)] = roots_shown(&component.views, call)[..]
            && let Some(given) = fills(call, &slot.name.text).filter(|given| is_one(given))
        {
            return self.body(self.file, given, None, true);
        }
        self.body(file, &component.views, Some(call), false)
    }

    fn body(&self, file: usize, shown: &[Was], call: Option<&tree::ViewCall>, is_given: bool) -> Body {
        let given = call.map_or_else(Default::default, |call| {
            self.whole.decided.given_in(self.project, self.know, self.file, call)
        });
        let loose = self.whole.decided.loose(self.project, self.know, file, shown, &given);
        let filling = call.map(|call| self.filling(call));
        let all = Shown::new(Views::Old(shown), file);
        let body = self.body_of(filling.as_ref().map_or(all, |filling| all.given(filling)), loose);
        let roots = call.map_or_else(|| roots(shown), |call| roots_shown(shown, call));
        let sides = match roots[..] {
            [root] if body.is_one => self.sides_of(file, std::slice::from_ref(root), 32),
            _ => Vec::new(),
        };
        Body { is_given, sides, ..body }
    }

    fn filling<'c>(&self, call: &'c tree::ViewCall) -> Shown<'c>
    where
        'a: 'c,
    {
        let within = self.whole.uses.used(call).and_then(|used| used.within);
        Shown::new(Views::Old(call.views.as_deref().unwrap_or_default()), self.file).within(within)
    }

    fn converted_body(&self, file: usize, component: &Component, call: &tree::ViewCall) -> Body {
        let shown = &component.views[..];
        let loose = self.whole.decided.loose_converted(self.project, self.know, file, component, call);
        let filling = self.filling(call);
        let body = self.body_of(Shown::new(Views::New(shown), file).given(&filling), loose);
        let sides = if body.is_one { self.converted_sides(file, shown, 32) } else { Vec::new() };
        Body { sides, ..body }
    }

    fn body_of(&self, shown: Shown, loose: Loose) -> Body {
        let count = shown.count(self.project);
        let is_loose = loose != Loose::No;
        let is_hidden = count == 1 && !is_loose && !shown.is_found(self.project);
        let (is_one, is_empty) = (count == 1 && !is_hidden || is_loose && count == 0, count == 0);
        let body = Body {
            root: None,
            is_one,
            is_hidden,
            loose,
            is_given: false,
            is_empty,
            splits: Splits::No,
            sides: Vec::new(),
        };
        if is_loose || !is_one {
            return Body { root: Some(if is_loose { "Group" } else { "VStack" }.into()), ..body };
        }
        let root = shown.root(self.project, &mut |call| match call {
            Call::Old(call) if call.name.text == "Path" || is_path(call) => ("Path".into(), Splits::No),
            Call::Old(call) => {
                let splits = Splits::of(splits_its_views(call), plain_props(call).has(PropKey::Align));
                (new_name(&call.name.text).into(), splits)
            }
            Call::New(call) => (call.name.text.clone(), splits_its_row(call)),
        });
        let (root, splits) = root.unzip();
        Body { root, splits: splits.unwrap_or_default(), ..body }
    }

    fn ask_unknown_argument(&mut self, place: Place, component: &str) {
        let what = format!("{component} has no such parameter");
        self.ask(place, "an argument that nothing takes", &what);
    }

    fn argument_value(
        &mut self,
        component: &str,
        parameter: &str,
        is_bound: bool,
        e: &tree::Expr,
        want: &Ty,
    ) -> ArgumentValue {
        if !is_bound {
            return ArgumentValue::Value(self.value(e, want));
        }
        if let Some(target) = self.target(e) {
            return ArgumentValue::Binding(target);
        }
        let what = format!("{component} changes `{parameter}`, so it needs a $state");
        self.ask(e.place, "a parameter that a component changes", &what);
        ArgumentValue::Value(self.natural(e))
    }

    fn component_call(&mut self, file: usize, component: &'a tree::Component, call: &'a tree::ViewCall) -> Vec<View> {
        let owner = Owner::Component(file, component.name.text.clone());
        let mut arguments = Vec::new();
        let matched = matched_names(&component.parameters, &call.arguments);
        for argument in &call.arguments {
            let Some(e) = argument.expr() else { continue };
            let at = matched.iter().position(|given| given.is_some_and(|given| std::ptr::eq(given, argument)));
            let Some(parameter) = at.map(|at| &component.parameters[at]) else {
                self.ask_unknown_argument(e.place, &component.name.text);
                continue;
            };
            let is_bound = self.know.callers_bind(&parameter.name);
            let want = self.slot_type(&parameter.name);
            let value = self.argument_value(&component.name.text, &parameter.name.text, is_bound, e, &want);
            arguments.push(Argument { label: argument.label.clone(), value });
        }
        arguments.extend(self.states_for(&owner));
        let shows_content = Shown::new(Views::Old(&component.views), file).is_only_the_given(self.project);
        let body = match given_alone(call).filter(|_| shows_content) {
            Some(given) => self.body(self.file, given, None, true),
            None => self.body_of_use(file, component, call),
        };
        let heard = self.heard(&owner, call.place);
        self.dressed(call, &component.name.text, arguments, heard, body)
    }

    fn dressed(
        &mut self,
        call: &'a tree::ViewCall,
        component: &str,
        arguments: Vec<Argument>,
        heard: Vec<Modifier>,
        body: Body,
    ) -> Vec<View> {
        let Body { root, is_one, is_hidden, loose, is_given, is_empty, splits, sides } = body;
        let around = std::mem::replace(&mut self.holder, Holder::Unknown);
        let mut block = self.filled(call);
        self.holder = around;
        let mut props = Props::default();
        self.collect(&call.modifiers, &mut props);
        if let Some(action) = &call.action {
            let given = Given::Block { body: action, place: Place::default(), is_exclusive: false };
            props.put(Prop { key: PropKey::OnTap, given, place: call.place });
        }
        self.ask_what_is_set_twice(component, &sides, &props);
        let changes_the_side = |prop: &&Prop| splits == Splits::AtItsSide || !is_across(&prop.given);
        if splits != Splits::No
            && let Some(prop) = props.find(PropKey::Align).filter(|p| !is_nil(&p.given)).filter(changes_the_side)
        {
            let what = format!(
                "the button that {component} shows has its views in an HStack now, which this doesn't reach: give \
                 {component} a parameter for the side, and that HStack its alignment:"
            );
            self.ask(prop.place, "an align on a component's button", &what);
        }
        let has_looks = !props.all.is_empty() || props.geometry.is_some() || !props.unknown.is_empty();
        let has_looks = has_looks || !props.over.is_empty();
        self.around = self.around_of(call);
        self.may_be_decided = loose == Loose::Maybe;
        self.on_use = true;
        let mut modifiers = self.looks(root.as_deref().unwrap_or_default(), &mut props);
        self.on_use = false;
        let is_kept =
            std::mem::take(&mut self.may_be_decided) && modifiers.iter().any(|modifier| !fits_a_group(modifier));
        let is_loose = loose != Loose::No && !is_kept;
        modifiers.extend(self.covers(props.over));
        if is_given && is_one && !is_loose {
            modifiers = held_by_the_given(block.as_mut(), modifiers);
        }
        let is_given = is_given && !modifiers.is_empty();
        let (own, around) = if (is_one && !is_given) || !has_looks {
            modifiers.extend(heard);
            (modifiers, Vec::new())
        } else {
            (heard, modifiers)
        };
        let library = call.file.clone();
        let name = Name { text: own_view(&call.name.text), place: call.name.place };
        let made = ViewCall { library, name, arguments, block, modifiers: own, place: call.place };
        let shows_several = has_looks && !is_one && !is_loose;
        if around.is_empty() && !shows_several {
            return vec![View::Call(made)];
        }
        let holder = if is_loose { "Group" } else { "VStack" };
        if is_given && is_one && !is_loose {
            let what = format!(
                "{component} shows only the view it's given, so a modifier here took the place of the same one there, \
                 and now both count: keep one of them"
            );
            self.ask(call.place, "a modifier that its component sets too", &what);
        } else if is_hidden {
            let what = format!(
                "{component} shows one view, which stands in a slot of a component, and these modifiers went on it. \
                 They stand on a VStack around it now, which can be larger or smaller: put them on that view"
            );
            self.ask(call.place, "modifiers on a view that a slot shows", &what);
        } else {
            let shows = if is_empty { "no view" } else { "several views" };
            let what = format!("{component} shows {shows}, so its modifiers stand on a {holder} around it");
            self.tell(call.place, Level::Info, "modifiers on a component of several views", &what);
        }
        let made = vec![View::Call(made)];
        vec![match is_loose {
            true => self::call(holder, Vec::new(), Some(made), around, Place::default()),
            false => self.stack(made, around, Place::default()),
        }]
    }

    pub fn stack(&self, views: Vec<View>, modifiers: Vec<Modifier>, place: Place) -> View {
        let arguments = vec![labelled("spacing", make::int(8)), labelled("alignment", make::dot("center"))];
        call("VStack", arguments, Some(views), modifiers, place)
    }

    fn gather(&mut self, name: &str, call: &'a tree::ViewCall, props: &mut Props<'a>) -> Option<&'a tree::Expr> {
        use PropKey::*;
        let place = call.place;
        let mut title = None;
        let is_exclusive = super::props::is_exclusive(&call.arguments);
        for argument in &call.arguments {
            let label = argument.label.as_ref().map(|label| label.text.as_str());
            let e = match &argument.value {
                tree::Value::Actions(body, at) => {
                    let key = match label {
                        None | Some("action") => Some(OnTap),
                        Some(label) => super::props::event_key(label),
                    };
                    let given = Given::Block { body, place: *at, is_exclusive };
                    match key {
                        Some(key) => props.put(Prop { key, given, place }),
                        None => self.ask(*at, "an action that can't be read", "write it after the view, with .on…"),
                    }
                    continue;
                }
                tree::Value::Expr(e) => e,
            };
            let is_field = matches!(name, "TextField" | "SearchField");
            let key = match (name, label) {
                ("Button", Some("exclusive")) => continue,
                (_, None) if matches!(e.kind, Old::Binding(_)) => Binding,
                ("List" | "ScrollView" | "Scroll", None) if matches!(e.kind, Old::Case(..)) => Vertical,
                ("List" | "ScrollView" | "Scroll", Some("axis")) => Vertical,
                ("LazyGrid" | "LazyVGrid" | "Grid", None) => Columns,
                ("Text", None) => Text,
                ("Image" | "Media", None) => Image,
                (_, None) if is_field => Placeholder,
                ("Progress" | "ProgressBar" | "Slider" | "StepSlider", None) => Value,
                ("Rect" | "Rectangle" | "Path", None) => PathData,
                ("Button" | "Toggle" | "CheckBox" | "RadioButton", None) => {
                    title = Some(e);
                    continue;
                }
                (_, None) => Spacing,
                (_, Some("text")) if is_field => Binding,
                ("Slider", Some("value")) => Binding,
                ("Toggle" | "CheckBox" | "RadioButton", Some("isOn")) | (_, Some("binding")) => Binding,
                ("Pager", Some("selection")) => Binding,
                ("CheckBox", Some("mixed")) => Markers,
                ("ScrollView" | "Scroll", Some("offset")) => ScrollBinding,
                ("ScrollView" | "Scroll", Some("reveal")) => Position,
                ("ScrollView" | "Scroll", Some("wheel")) => StripWheel,
                (_, Some(label)) => match label_key(label, label) {
                    Some(key) => key,
                    None => {
                        if loom_compiler::next::table::view(new_name(name)).is_some() {
                            let what = format!("{name} has no `{label}:`");
                            self.ask(e.place, "an argument that nothing takes", &what);
                        }
                        continue;
                    }
                },
            };
            props.put(Prop { key, given: Given::One(e), place });
        }
        if let Some(action) = &call.action {
            let given = Given::Block { body: action, place: Place::default(), is_exclusive };
            props.put(Prop { key: OnTap, given, place });
        }
        title
    }

    fn built_in_view(&mut self, call: &'a tree::ViewCall) -> Vec<View> {
        let old = call.name.text.as_str();
        let mut props = Props::default();
        let title = self.gather(old, call, &mut props);
        self.collect(&call.modifiers, &mut props);
        let mut name = new_name(old);
        if name == "Rectangle" && props.has(PropKey::PathData) {
            name = "Path";
        }
        if !KNOWN.contains(&name) || matches!(old, "Physics") {
            return vec![self.foreign(call)];
        }
        let children = call.views.as_deref().unwrap_or_default();
        props.is_titled = name == "Button" && title.is_some() && children.is_empty();
        let place = call.place;
        let mut loads = self.take_loading(&mut props);
        let is_scroll = name == "ScrollView" && axis(call) != Some(Axis::Across);
        let is_down = is_scroll || (name == "List" && axis(call) == Some(Axis::Down));
        let mut growing = None;
        let mut why_not =
            "only a List or a ScrollView that scrolls down loads more: put .onLoadMore on the one that grows"
                .to_owned();
        if is_down {
            let is_above = self.scroll_end.as_ref().is_some_and(|end| !end.has(call));
            if name == "List" && loads.is_some() && is_above {
                let what = "it asked near the end of all that scrolls, and asks near the end of this list now: \
                            look if something stands below it";
                self.look(place, "a list that loads more", what);
            }
            loads = loads.or_else(|| self.waiting_for(call));
        } else if let Some(more) = &loads {
            let found = growing::growing(self.project, self.file, call);
            let is_free = self.scroll_load.is_none() && (found.list.is_none() || found.count > 1);
            let end = self.scroll_end.as_ref().filter(|end| is_free && end.takes && end.has(call));
            let hidden = end.is_some_and(|end| end.is_hidden(call));
            let unknown = end.and_then(|end| end.names.iter().find(|name| asks_with(more, name)));
            if hidden {
                why_not = "a hidden view asked for nothing: put .onLoadMore on the scroll view around it, \
                           and say when"
                    .into();
            } else if let Some(name) = unknown {
                why_not = format!(
                    "the scroll view around it has to ask, and doesn't know `{name}`: put .onLoadMore there with \
                     what `{name}` is"
                );
            } else if end.is_some() {
                self.scroll_load = loads.take();
                let what = "the scroll view around it asks for more now, near the end of all that scrolls";
                self.tell(place, Level::Info, "a view that loads more", what);
            } else if let Some(list) = found.list {
                self.waiting_load.extend(loads.take().map(|loads| (list, loads)));
                growing = Some((list, found.count));
            }
        }
        let mut arguments = Vec::new();
        let mut views = None;
        name.clone_into(&mut self.view);
        match name {
            "VStack" | "HStack" | "ZStack" => {
                let align = self.stack_arguments(name, &mut props, &mut arguments);
                views = Some(self.views_in(Holder::Stack(name, align), children));
            }
            "Wrap" => {
                let spacing = self.spacing(&mut props, 6);
                arguments.push(labelled("spacing", spacing.clone()));
                arguments.push(labelled("rowSpacing", spacing));
                views = Some(self.views_in(Holder::Other, children));
            }
            "Grid" => {
                let columns = props.take(PropKey::Columns);
                let columns = columns.map_or_else(|| make::int(2), |prop| self.given(&prop, &Ty::Int));
                arguments.push(labelled("columns", columns));
                let spacing = self.spacing(&mut props, 8);
                arguments.push(labelled("spacing", spacing.clone()));
                arguments.push(labelled("rowSpacing", spacing));
                views = Some(self.views_in(Holder::Other, children));
            }
            "Group" => views = Some(self.views(children)),
            "ViewThatFits" => views = Some(self.views_in(Holder::Other, children)),
            "Spacer" => {
                for key in [PropKey::Spacing, PropKey::MinValue] {
                    if let Some(prop) = props.take(key) {
                        let what = "a Spacer's size did nothing, and is left out: write Spacer(min:) if you meant one";
                        self.look(prop.place, "a modifier that did nothing", what);
                    }
                }
            }
            "Text" => {
                views = self.text(call, &mut props, &mut arguments);
            }
            "Path" => {
                if let Some(data) = props.take(PropKey::PathData) {
                    arguments.push(plain(self.given(&data, &Ty::Text)));
                }
                let rule = props.take(PropKey::FillRule);
                if rule.is_some_and(|rule| word(&rule.given) == Some("evenOdd")) {
                    arguments.push(labelled("holes", make::yes(true)));
                }
            }
            "Image" => {
                for (key, label) in
                    [(PropKey::Image, ""), (PropKey::HoverImage, "hover"), (PropKey::PressImage, "press")]
                {
                    let Some(prop) = props.take(key) else { continue };
                    let value = self.given(&prop, &Ty::Image);
                    arguments.push(if label.is_empty() { plain(value) } else { labelled(label, value) });
                }
            }
            "Surface" => {
                if let Some(prop) = props.take(PropKey::Image) {
                    arguments.push(plain(self.given(&prop, &Ty::Text)));
                }
                let what = "Surface shows what Media did: if the app puts a control of its own there, write Port";
                self.look(place, "a Media view", what);
            }
            "ScrollView" => {
                self.scroll_arguments(&mut props, &mut arguments);
                let end = is_scroll.then(|| self.end_of(children, loads.is_none()));
                let outer = (std::mem::replace(&mut self.scroll_end, end), self.scroll_load.take());
                views = Some(self.views_in(Holder::Other, children));
                loads = loads.or(self.scroll_load.take());
                (self.scroll_end, self.scroll_load) = outer;
            }
            "List" => {
                if self.whole.alone.contains(&std::ptr::from_ref(call)) {
                    let what = match loads {
                        Some(_) => {
                            "no ScrollView was around it, so it didn't scroll and never asked for more rows: every \
                             List scrolls now, and this one asks near its end"
                        }
                        None => "no ScrollView was around it, so it didn't scroll: every List does now",
                    };
                    self.look(place, SCROLLS, what);
                }
                self.list_arguments(old, &mut props, &mut arguments);
                views = Some(self.views_in(Holder::Other, children));
            }
            "Pager" => {
                let page = props.take(PropKey::Binding);
                arguments.extend(page.and_then(|page| self.bound(&page, "Pager")));
                views = Some(self.views_in(Holder::Other, children));
            }
            "Button" => views = self.button(title, call, &mut props, &mut arguments),
            "Toggle" | "CheckBox" | "RadioButton" => {
                views = self.flipped((name, place), title, children, &mut props, &mut arguments);
            }
            "Slider" | "Progress" => self.ranged(name, &mut props, &mut arguments),
            "Segments" | "ComboBox" => views = self.options(name, &mut props, &mut arguments),
            "TextField" => {
                match props.take(PropKey::Binding) {
                    Some(text) => arguments.extend(self.bound(&text, "TextField")),
                    None => {
                        let what = "a field without a state: give it one, TextField($text)";
                        self.ask(place, "a control without a state", what);
                    }
                }
                if let Some(prop) = props.take(PropKey::Placeholder) {
                    arguments.push(labelled("placeholder", self.given(&prop, &Ty::Text)));
                }
                if old == "SearchField" {
                    let what = "SearchField is a TextField now, without its icon and its button that clears it: \
                                put those around it";
                    self.look(place, "a search field", what);
                }
            }
            _ => {}
        }
        self.around = self.around_of(call);
        let mut modifiers = self.looks(name, &mut props);
        if let Some((list, count)) = growing {
            loads = self.waiting_for(list);
            if loads.is_none() && count > 1 {
                let what = "one List inside asks for more rows now, and it isn't all that can grow: see what does";
                self.ask(place, "a view that loads more", what);
            } else if loads.is_none() {
                let what = "the list inside asks for more rows now, near its own end";
                self.tell(place, Level::Info, "a view that loads more", what);
            }
        }
        if let Some(loads) = loads.as_ref().filter(|_| !is_down) {
            self.ask(loads.place, "a view that loads more", &why_not);
        }
        let again = loads.as_ref().filter(|_| is_down);
        let again = again.and_then(|loads| self.loads_again.iter().find(|(place, _)| *place == loads.place));
        if let Some(&(asked, token)) = again {
            let counted = counts(token).and_then(as_written);
            if is_scroll {
                let what = "a ScrollView asks again only after `when:` was false: write when: hasMore && !loading, \
                            with a state of the page's that is true while it loads";
                self.ask(asked, "a view that loads more", what);
            } else if !counted.is_some_and(|list| has_rows_of(children, &list)) {
                let what = "a List asks again when it has another number of rows, or after `when:` was false, and not \
                            when its token changes: write when: hasMore && !loading, with a state of the page's that \
                            is true while it loads";
                self.ask(asked, "a view that loads more", what);
            }
        }
        modifiers.extend(loads);
        modifiers.extend(self.covers(props.over));
        let views = views.filter(|views| !views.is_empty());
        vec![self::call(name, arguments, views, modifiers, place)]
    }

    fn foreign(&mut self, call: &'a tree::ViewCall) -> View {
        let name = &call.name.text;
        let what = match name.as_str() {
            "Scene3D" | "Physics" | "Particles" => format!("{name} left the language: the app draws it, in a Surface"),
            "StepSlider" => "StepSlider goes: use Slider($value, step: …)".into(),
            _ => format!("nothing is called {name}: import it, or make it a component or an extern drawing"),
        };
        self.ask(call.place, "a view without a new form", &what);
        let arguments = self.plain_arguments(&call.arguments);
        let views = self.views_in(Holder::Other, call.views.as_deref().unwrap_or_default());
        let mut props = Props::default();
        self.collect(&call.modifiers, &mut props);
        let modifiers = self.looks("", &mut props);
        let name = super::types::capital(name);
        self::call(&name, arguments, (!views.is_empty()).then_some(views), modifiers, call.place)
    }

    fn spacing(&mut self, props: &mut Props<'a>, otherwise: i64) -> Expr {
        match props.take(PropKey::Spacing) {
            Some(prop) => self.length_or(&prop, Some(Usual::int(otherwise))),
            None => make::int(otherwise),
        }
    }

    fn stack_arguments(&mut self, name: &str, props: &mut Props<'a>, arguments: &mut Vec<Argument>) -> Option<Expr> {
        if name != "ZStack" {
            let spacing = self.spacing(props, 8);
            if spacing.kind != make::int(0).kind {
                arguments.push(labelled("spacing", spacing));
            }
        } else if let Some(prop) = props.take(PropKey::Spacing) {
            self.tell(prop.place, Level::Info, "a modifier that did nothing", "a ZStack has no spacing: left out");
        }
        let (kind, usual) = match name {
            "VStack" => ("HorizontalAlignment", "leading"),
            "HStack" => ("VerticalAlignment", "center"),
            _ => ("Alignment", "center"),
        };
        let align = match props.take(PropKey::Align) {
            Some(prop) => self.given(&prop, &Ty::BuiltIn(kind)),
            None => make::dot("center"),
        };
        if align.kind != make::dot(usual).kind {
            arguments.push(labelled("alignment", align.clone()));
        }
        Some(align).filter(is_plain_side)
    }

    fn text(
        &mut self,
        call: &'a tree::ViewCall,
        props: &mut Props<'a>,
        arguments: &mut Vec<Argument>,
    ) -> Option<Vec<View>> {
        if let Some(spans) = &call.views {
            return Some(spans.iter().filter_map(|span| self.span(span)).collect());
        }
        if let Some(prop) = props.take(PropKey::Spans) {
            arguments.push(labelled("spans", self.given(&prop, &Ty::list(Ty::BuiltIn("Span")))));
            return None;
        }
        let text = props.take(PropKey::Text).map(|prop| match prop.given {
            Given::One(e) => {
                let ty = self.ty(e);
                if ty.is_optional() && ty.plain() == &Ty::Text { self.shown(e) } else { self.words(e) }
            }
            _ => make::text(""),
        });
        arguments.push(plain(text.unwrap_or_else(|| make::text(""))));
        None
    }

    fn span(&mut self, view: &'a Was) -> Option<View> {
        let Was::Call(span) = view else {
            let what = "a text holds only Span(…): build the list, and give it with Text(spans:)";
            self.ask(view.place(), "something else than a Span in a text", what);
            return None;
        };
        let place = span.place;
        let mut props = Props::default();
        let mut rest = Vec::new();
        let mut arguments = Vec::new();
        let text = span.arguments.first().and_then(tree::Argument::expr);
        let mut has_image = false;
        for modifier in &span.modifiers {
            let first = modifier.arguments.first().and_then(tree::Argument::expr);
            let at = modifier.place;
            let mut one = |name: &str, arguments: Vec<Argument>| {
                rest.push(Modifier { name: make::name(name), arguments, block: None, place: at });
            };
            match modifier.name.text.as_str() {
                "image" => {
                    if let Some(e) = first {
                        arguments.push(labelled("image", self.value(e, &Ty::Image)));
                        has_image = true;
                    }
                    let is_empty = text.is_some_and(|e| e.text() == Some(""));
                    if !is_empty {
                        self.look(at, "a picture in a text", "the span shows its picture, and no longer its own text");
                    }
                }
                "link" => {
                    let target = first.map_or_else(|| make::text(""), |e| self.words(e));
                    one("link", vec![plain(target)]);
                }
                "spoiler" => match first {
                    None => one("spoiler", Vec::new()),
                    Some(e) if matches!(e.kind, Old::Bool(true)) => one("spoiler", Vec::new()),
                    Some(e) if matches!(e.kind, Old::Bool(false)) => {}
                    Some(e) => {
                        let value = self.truth(e);
                        one("spoiler", vec![plain(value)]);
                        self.ask(at, "a modifier with a condition", ".spoiler() takes no condition: use two texts");
                    }
                },
                "code" | "emoji" | "badge" => {
                    let what = match modifier.name.text.as_str() {
                        "code" => ".code() goes: use .font(design: .monospaced) and .background",
                        "badge" => ".badge() goes: use .background(color, radius:) once it is there",
                        _ => ".emoji() goes: it is Span(image:) now",
                    };
                    self.ask(at, "a modifier without a new form", what);
                    let value = first.map(|e| plain(self.natural(e))).into_iter().collect();
                    one(&modifier.name.text, value);
                }
                _ => self.collect(std::slice::from_ref(modifier), &mut props),
            }
        }
        if !has_image {
            let text = text.map_or_else(|| make::text(""), |e| self.words(e));
            arguments.insert(0, plain(text));
        }
        self.around = self.around_of(span);
        let mut modifiers = self.looks("Span", &mut props);
        modifiers.extend(rest);
        modifiers.sort_by_key(|modifier| modifier.place.start);
        Some(call("Span", arguments, None, modifiers, place))
    }

    fn axis(&mut self, props: &mut Props<'a>, arguments: &mut Vec<Argument>) {
        if let Some(prop) = props.take(PropKey::Vertical)
            && word(&prop.given) == Some("horizontal")
        {
            arguments.push(plain(make::dot("horizontal")));
        }
    }

    fn end(&mut self, props: &mut Props<'a>, arguments: &mut Vec<Argument>) {
        const TURNS: &[PropKey] = &[
            PropKey::Scale,
            PropKey::ScaleX,
            PropKey::ScaleY,
            PropKey::PressScale,
            PropKey::Rotation,
            PropKey::Transform,
            PropKey::Keyframes,
            PropKey::Transition,
        ];
        let turns = TURNS.iter().any(|key| props.has(*key));
        let anchor = if turns { props.find(PropKey::Anchor).cloned() } else { props.take(PropKey::Anchor) };
        if let Some(prop) = anchor {
            let is_point = match &prop.given {
                Given::Fields(_) => true,
                Given::One(e) => matches!(e.kind, Old::List(_)),
                _ => false,
            };
            match word(&prop.given) {
                _ if is_point => {}
                Some("bottom") => arguments.push(labelled("anchor", make::dot("end"))),
                Some(end @ ("end" | "trailing")) if !turns => {
                    let what = format!("anchor: .{end} did nothing: write anchor: .end to start at the end");
                    self.look(prop.place, "a word that did nothing", &what);
                }
                Some(_) => {}
                None => {
                    self.ask(
                        prop.place,
                        "an anchor from a value",
                        "say .anchor: .start or .end, or a choice of the two",
                    );
                }
            }
        }
    }

    fn scroll_arguments(&mut self, props: &mut Props<'a>, arguments: &mut Vec<Argument>) {
        self.axis(props, arguments);
        self.end(props, arguments);
        if let Some(prop) = props.take(PropKey::ScrollBinding) {
            let target = if let Given::One(e) = prop.given { self.target(e) } else { None };
            match target {
                Some(target) => {
                    arguments
                        .push(Argument { label: Some(make::name("offset")), value: ArgumentValue::Binding(target) });
                }
                None => {
                    let what = "ScrollView(offset:) takes a $state that it writes to";
                    self.ask(prop.place, "a control without a state", what);
                }
            }
        }
        if let Some(prop) = props.take(PropKey::Position) {
            let what = "ScrollView(reveal:) goes: call scroll.to(id) where that value changes";
            self.ask(prop.place, "a scroll view that follows a value", what);
        }
        if let Some(prop) = props.take(PropKey::StripWheel) {
            self.tell(
                prop.place,
                Level::Info,
                "a modifier that did nothing",
                "`wheel:` goes: a wheel scrolls it anyway",
            );
        }
    }

    fn list_arguments(&mut self, old: &str, props: &mut Props<'a>, arguments: &mut Vec<Argument>) {
        self.axis(props, arguments);
        if matches!(old, "HList" | "LazyHStack") {
            arguments.push(plain(make::dot("horizontal")));
        }
        let columns = match (props.take(PropKey::MinCellWidth), props.take(PropKey::Columns)) {
            (Some(prop), _) => {
                let width = self.length(&prop);
                Some(make::choice("fit", vec![plain(width)]))
            }
            (None, Some(prop)) => Some(self.given(&prop, &Ty::Int)),
            (None, None) => None,
        };
        let spacing = self.spacing(props, if columns.is_some() { 8 } else { 0 });
        if spacing.kind != make::int(0).kind {
            arguments.push(labelled("spacing", spacing.clone()));
        }
        if let Some(prop) = props.take(PropKey::RowSpacing) {
            let rows = self.length(&prop);
            if rows != spacing {
                let what = "a List has one spacing, for its rows and its columns";
                self.ask(prop.place, "a list with two spacings", what);
            }
        }
        if let Some(columns) = columns {
            arguments.push(labelled("columns", columns));
        }
        self.end(props, arguments);
    }

    fn bound(&mut self, prop: &Prop<'a>, name: &str) -> Option<Argument> {
        let Given::One(e) = prop.given else { return None };
        let may_be_plain = !matches!(name, "Pager");
        if self.is_binding(e)
            && let Some(target) = self.target(e)
        {
            return Some(Argument { label: None, value: ArgumentValue::Binding(target) });
        }
        if !may_be_plain {
            let what = "a Pager changes its page itself: give it a $state";
            self.ask(prop.place, "a control without a state", what);
        }
        Some(plain(self.natural(e)))
    }

    fn is_binding(&self, e: &tree::Expr) -> bool {
        match &e.kind {
            Old::Binding(_) => true,
            Old::Name(_) => match self.know.used(e) {
                Some(crate::know::Use::Slot(at)) => {
                    let slot = &self.know.slots[*at];
                    slot.kind == crate::know::SlotKind::Parameter && (slot.is_bound || slot.is_changed)
                }
                _ => false,
            },
            _ => false,
        }
    }

    fn room_in(&self, file: usize, views: &[Was], is_upright: bool, depth: usize) -> Room {
        let one = |view: &Was| match view {
            Was::Let(_) => Room::Own,
            Was::Content(_) | Was::Slot(_) => Room::Unknown,
            Was::For(it) => self.room_in(file, &it.views, is_upright, depth).at_times(),
            Was::If(it) => {
                let other = it.otherwise.as_ref();
                let other = other.map_or(Room::Own, |other| self.room_in(file, &other.body, is_upright, depth));
                self.room_in(file, &it.then, is_upright, depth).or(other)
            }
            Was::Call(call) => self.room_of(file, call, is_upright, depth),
        };
        views.iter().map(one).max().unwrap_or(Room::Own)
    }

    fn room_of(&self, file: usize, call: &tree::ViewCall, is_upright: bool, depth: usize) -> Room {
        let props = plain_props(call);
        let (most, size) =
            if is_upright { (PropKey::MaxHeight, PropKey::Height) } else { (PropKey::MaxWidth, PropKey::Width) };
        let grows =
            !is_upright && props.find(PropKey::Grow).is_some_and(|prop| is_constant(&prop.given) != Some(false));
        let fills = grows
            || props.find(most).is_some_and(|prop| is_infinite(&prop.given))
            || match call.name.text.as_str() {
                "Spacer" => !is_upright && !props.has(size),
                "Divider" => is_upright && !props.has(size),
                _ => false,
            };
        let used = call.file.as_ref().map_or(Some(file), |alias| self.project.alias(file, &alias.text));
        let component = used.and_then(|from| self.project.component(from, &call.name.text));
        let room = match component {
            _ if fills => Room::All,
            None if call.name.text == "Group" => {
                self.room_in(file, call.views.as_deref().unwrap_or_default(), is_upright, depth)
            }
            Some((at, component)) if depth < 8 => self.room_in(at, &component.views, is_upright, depth + 1),
            _ => Room::Own,
        };
        match props.find(PropKey::Hidden).map(|prop| is_constant(&prop.given)) {
            Some(Some(true)) => Room::Own,
            Some(None) => room.at_times(),
            _ => room,
        }
    }

    fn aside(&self, button: &tree::ViewCall) -> Aside {
        let within = self.whole.uses.used(button).and_then(|used| used.within);
        let children = button.views.as_deref().unwrap_or_default();
        Shown::new(Views::Old(children), self.file).within(within).aside(self.project, &self.whole.uses)
    }

    fn is_raised(&self, used: Use<'a>, depth: usize) -> bool {
        let props = plain_props(used.call);
        if props.has(PropKey::Aspect) {
            return true;
        }
        let own = props.find(PropKey::AlignSelf).map(|prop| given_stretches(&prop.given));
        let stands_in = |call: &tree::ViewCall, names: &[&str]| names.contains(&new_name(&call.name.text));
        match used.holder {
            shown::Holder::Page => true,
            _ if own == Some(true) => true,
            shown::Holder::Call(stack) if stands_in(stack, &["VStack"]) => props.has(PropKey::Grow),
            _ if own.is_some() => false,
            shown::Holder::Call(stack) if stands_in(stack, &["Grid"]) => true,
            shown::Holder::Call(stack) if stands_in(stack, &["HStack", "ZStack"]) => {
                plain_props(stack).find(PropKey::Align).is_some_and(|prop| given_stretches(&prop.given))
            }
            shown::Holder::Call(group) if stands_in(group, &["Group"]) => {
                self.whole.uses.used(group).is_some_and(|group| self.is_raised(group, depth))
            }
            shown::Holder::Root(file, name) if depth > 0 => {
                let Some((_, component)) = self.project.component(file, name) else { return false };
                let is_one = Shown::new(Views::Old(&component.views), file).count(self.project) == 1;
                self.whole.uses.of((file, name)).iter().any(|used| {
                    let props = plain_props(used.call);
                    let has_height =
                        [PropKey::Height, PropKey::MinHeight, PropKey::MaxHeight].iter().any(|key| props.has(*key));
                    (is_one || used.call.modifiers.is_empty()) && (has_height || self.is_raised(*used, depth - 1))
                })
            }
            _ => false,
        }
    }

    fn is_as_high_as_it_says(&self, button: &tree::ViewCall) -> bool {
        let Some(used) = self.whole.uses.used(button) else { return false };
        let props = plain_props(button);
        if [PropKey::MaxHeight, PropKey::Aspect, PropKey::AlignSelf, PropKey::Grow].iter().any(|key| props.has(*key)) {
            return false;
        }
        match used.holder {
            shown::Holder::Page => true,
            shown::Holder::Call(stack) => new_name(&stack.name.text) == "VStack" && props.has(PropKey::MinHeight),
            _ => false,
        }
    }

    fn fills_button(&mut self, children: &'a [Was], is_upright: bool, place: Place) -> bool {
        let room = self.room_in(self.file, children, is_upright, 0);
        let side = if is_upright { "high" } else { "wide" };
        let what = match room {
            Room::Own => return false,
            Room::All => return true,
            Room::Sometimes => format!(
                "this button is always as {side} as its place: it was so only with the view in it that takes the rest"
            ),
            Room::Unknown => {
                format!("this button is as {side} as what is in it, also when a view given to it fills it")
            }
        };
        self.look(place, "a button that fills its place at times", &what);
        room == Room::Sometimes
    }

    fn button(
        &mut self,
        title: Option<&'a tree::Expr>,
        button: &'a tree::ViewCall,
        props: &mut Props<'a>,
        arguments: &mut Vec<Argument>,
    ) -> Option<Vec<View>> {
        let (children, place) = (button.views.as_deref().unwrap_or_default(), button.place);
        let spacing = props.take(PropKey::Spacing);
        let justify = props.take(PropKey::Justify);
        let is_many = most(children) + usize::from(title.is_some()) > 1;
        let has = |keys: &[PropKey]| keys.iter().any(|key| props.has(*key));
        let has_width = props.has(PropKey::Width);
        let is_wide = has(&[PropKey::Width, PropKey::MinWidth, PropKey::MaxWidth, PropKey::Grow]);
        let is_high = has(&[PropKey::Height, PropKey::MinHeight, PropKey::MaxHeight]);
        let mut spread = None;
        if let Some(prop) = &justify {
            match word(&prop.given) {
                Some("center" | "middle") => {}
                _ => spread = Some(self.chosen_as(prop, "Justify")),
            }
        }
        let is_upright = |prop: &Prop| {
            let is_flat =
                matches!(word(&prop.given), Some("leading" | "trailing" | "left" | "right" | "center" | "middle"));
            !is_flat && is_constant(&prop.given) != Some(false)
        };
        let across = if is_many { props.take_if(PropKey::Align, is_upright) } else { None };
        if let Some(title) = title {
            if children.is_empty() {
                arguments.push(plain(self.words(title)));
                if let (Some(prop), Some(_)) = (justify, spread) {
                    let what = "a button with a title has it in the middle: put a Text in an HStack inside to move it";
                    self.ask(prop.place, "a button that spreads what is in it", what);
                }
                return None;
            }
            let what = "a button has a title or views: the title is a Text beside them now, in the plain look";
            self.look(title.place, "a button with a title and views", what);
        }
        if is_many && let Some(shape) = children.iter().find_map(without_size) {
            let what = "a shape without a size beside others in a button can get another one now: give it a frame";
            self.look(shape.place, "a shape without a size in a button", what);
        }
        let is_row = is_many || spread.is_some();
        let across = across.map(|prop| self.chosen_as(&prop, "VerticalAlignment"));
        let align = match &across {
            Some(align) => Some(align.clone()).filter(is_plain_side),
            None => own_align(props),
        };
        let is_exact =
            props.has(PropKey::Height) || props.find(PropKey::MaxHeight).is_some_and(|prop| is_infinite(&prop.given));
        let mut views = self.views_in(Holder::Stack(if is_row { "HStack" } else { "Button" }, align), children);
        if let Some(title) = title {
            let text = plain(self.words(title));
            views.insert(0, call("Text", vec![text], None, Vec::new(), Place::default()));
        }
        if is_row {
            let spacing = spacing.map_or_else(|| make::int(6), |prop| self.length_or(&prop, Some(Usual::int(6))));
            let mut stack = Vec::new();
            if is_many && spacing.kind != make::int(0).kind {
                stack.push(labelled("spacing", spacing));
            }
            let aside = if across.is_some() { Aside::Surely } else { self.aside(button) };
            stack.extend(across.map(|align| labelled("alignment", align)));
            let modifier = |name: &str, arguments: Vec<Argument>| Modifier {
                name: make::name(name),
                arguments,
                block: None,
                place: Place::default(),
            };
            let mut looks = Vec::new();
            let is_spread = spread.is_some();
            looks.extend(spread.map(|how| modifier("justify", vec![plain(how)])));
            let has_shape = has_width && children.iter().any(is_shape);
            if (is_wide && is_spread) || has_shape || self.fills_button(children, false, place) {
                looks.push(modifier("fillWidth", Vec::new()));
            }
            let is_aside = aside != Aside::Never;
            let has_its_height = is_exact || self.is_as_high_as_it_says(button);
            if has_its_height && is_aside || is_high && self.fills_button(children, true, place) {
                looks.push(modifier("fillHeight", Vec::new()));
            } else if is_aside
                && (props.has(PropKey::MinHeight)
                    || self.whole.uses.used(button).is_some_and(|it| self.is_raised(it, 8)))
            {
                let what = "a view that stood at the button's top or bottom stands at that of the HStack inside now, \
                            which is only as high as what is in it: give the button a height:, and the HStack \
                            .fillHeight()";
                self.ask(place, "a side in a button", what);
            }
            views = vec![call("HStack", stack, Some(views), looks, Place::default())];
        }
        Some(views)
    }

    fn flipped(
        &mut self,
        (name, place): (&'a str, Place),
        title: Option<&'a tree::Expr>,
        children: &'a [Was],
        props: &mut Props<'a>,
        arguments: &mut Vec<Argument>,
    ) -> Option<Vec<View>> {
        let state = props.take(PropKey::Binding);
        let value = props.take(PropKey::Value);
        match (&state, &value) {
            (Some(state), _) => {
                let on = self.bound(state, name);
                arguments.extend(on);
                if name == "RadioButton" {
                    arguments.push(plain(make::yes(true)));
                }
            }
            (None, Some(Prop { given: Given::One(e), .. })) => {
                let pair = match &e.kind {
                    Old::Binary(BinaryOp::Eq, a, b) if name == "RadioButton" => Some((&**a, &**b)),
                    _ => None,
                };
                if let Some((a, b)) = pair {
                    let both = self.natural(e);
                    match both.kind {
                        ExprKind::Binary(_, a, b) => arguments.extend([plain(*a), plain(*b)]),
                        _ => arguments.extend([plain(self.natural(a)), plain(self.natural(b))]),
                    }
                } else {
                    arguments.push(plain(self.truth(e)));
                    if name == "RadioButton" {
                        arguments.push(plain(make::yes(true)));
                    }
                }
            }
            _ => {
                self.ask(title.map(|e| e.place).unwrap_or_default(), "a control without a state", "give it a $state");
                arguments.push(plain(make::yes(false)));
            }
        }
        if let Some(prop) = props.take(PropKey::Markers) {
            arguments.push(labelled("mixed", self.given(&prop, &Ty::Bool)));
        }
        let mut views = Vec::new();
        if title.is_some() || !children.is_empty() {
            let what = "its label was never drawn, and shows beside it now: what is around it moves";
            self.look(place, "a control with a label", what);
        }
        if let Some(title) = title {
            let text = plain(self.words(title));
            views.push(call("Text", vec![text], None, Vec::new(), Place::default()));
        }
        let align = own_align(props);
        views.extend(self.views_in(Holder::Stack(name, align), children));
        self.control = state.or(value).and_then(|prop| match prop.given {
            Given::One(e) => as_written(e),
            _ => None,
        });
        Some(views)
    }

    fn ranged(&mut self, name: &str, props: &mut Props<'a>, arguments: &mut Vec<Argument>) {
        match (props.take(PropKey::Binding), props.take(PropKey::Value)) {
            (Some(state), _) => arguments.extend(self.bound(&state, name)),
            (None, Some(value)) => arguments.push(plain(self.given(&value, &Ty::Number))),
            (None, None) => arguments.push(plain(make::int(0))),
        }
        for (key, label, usual) in [(PropKey::MinValue, "min", 0), (PropKey::MaxValue, "max", 1)] {
            if let Some(prop) = props.take(key) {
                let value = self.given(&prop, &Ty::Number);
                if value.kind != make::int(usual).kind {
                    arguments.push(labelled(label, value));
                }
            }
        }
        if let Some(prop) = props.take(PropKey::Step) {
            let value = self.given(&prop, &Ty::Number);
            if name == "Slider" && is_constant(&prop.given) != Some(false) {
                arguments.push(labelled("step", value));
            }
        }
        if let Some(prop) = props.take(PropKey::Ticks) {
            let value = self.given(&prop, &Ty::Number);
            if name == "Slider" && is_constant(&prop.given) != Some(false) {
                arguments.push(labelled("ticks", value));
            }
        }
    }

    fn options(&mut self, name: &str, props: &mut Props<'a>, arguments: &mut Vec<Argument>) -> Option<Vec<View>> {
        match (props.take(PropKey::Binding), props.take(PropKey::Value)) {
            (Some(state), _) => arguments.extend(self.bound(&state, name)),
            (None, Some(value)) => arguments.push(plain(self.given(&value, &Ty::Int))),
            (None, None) => arguments.push(plain(make::int(0))),
        }
        let titles = props.take(PropKey::Steps)?;
        let Given::One(e) = titles.given else { return None };
        let option = |value: Expr, title: Expr| {
            let text = call("Text", vec![plain(title)], None, Vec::new(), Place::default());
            call("Option", vec![plain(value)], Some(vec![text]), Vec::new(), Place::default())
        };
        if let Old::List(items) = &e.kind {
            let all = items.iter().enumerate().map(|(i, item)| {
                let title = self.words(item);
                option(make::int(i as i64), title)
            });
            return Some(all.collect());
        }
        let item = self.ty(e).element();
        let list = self.natural(e);
        let title = make::named("title");
        let title = if self.know.is_record(&item) { make::member(title, "title") } else { title };
        let each = option(make::named("i"), title);
        Some(vec![View::For(For {
            item: make::name("title"),
            index: Some(make::name("i")),
            list,
            key: Some(make::named("i")),
            body: vec![each],
            modifiers: Vec::new(),
            place: Place::default(),
        })])
    }

    fn end_of(&self, views: &'a [Was], takes: bool) -> ScrollEnd {
        let mut end = ScrollEnd { calls: Vec::new(), names: Vec::new(), takes };
        let (mut views, mut is_hidden) = (views, false);
        loop {
            end.names.extend(views.iter().filter_map(|view| match view {
                Was::Let(local) => Some(self.renamed(&local.name.text)),
                _ => None,
            }));
            let Some(Was::Call(call)) = views.last() else { return end };
            is_hidden |= call.modifiers.iter().any(|modifier| {
                let first = modifier.arguments.first().and_then(tree::Argument::expr);
                modifier.name.text == "hidden" && first.is_none_or(|e| is_constant(&Given::One(e)) != Some(false))
            });
            end.calls.push((call, is_hidden));
            views = match &call.views {
                Some(views) if call.name.text == "VStack" => views,
                _ => return end,
            };
        }
    }

    fn waiting_for(&mut self, list: *const tree::ViewCall) -> Option<Modifier> {
        let at = self.waiting_load.iter().position(|(waits, _)| std::ptr::eq(*waits, list))?;
        Some(self.waiting_load.remove(at).1)
    }

    fn take_loading(&mut self, props: &mut Props<'a>) -> Option<Modifier> {
        let prop = props.take(PropKey::LoadMore)?;
        let place = prop.place;
        let Given::Fields(fields) = &prop.given else { return None };
        let find = |name: &str| fields.iter().find(|(label, _)| *label == name).map(|(_, e)| *e);
        let within = find("threshold").map_or_else(|| make::int(1500), |e| self.number(e));
        let mut arguments = vec![labelled("within", within)];
        let mut when: Option<Expr> = None;
        let mut says_loading = false;
        for (label, is_not) in [("enabled", false), ("hasMore", false), ("loading", true)] {
            let Some(e) = find(label) else { continue };
            let value = self.truth(e);
            let value = if is_not { make::not(value) } else { value };
            if value.kind == make::yes(true).kind {
                continue;
            }
            says_loading |= is_not && !self.is_never(e);
            when = Some(match when {
                Some(first) => made(ExprKind::Binary(BinaryOp::And, Box::new(first), Box::new(value))),
                None => value,
            });
        }
        if let Some(token) = find("token").filter(|token| !says_loading && !matches!(token.kind, Old::Nil)) {
            self.loads_again.push((place, token));
        }
        arguments.extend(when.map(|when| labelled("when", when)));
        let id = find("id").or_else(|| find("value")).map(|e| self.words(e));
        let body = self.loading_action(id, place);
        let block = Block { names: Vec::new(), body: BlockBody::Actions(body), place: Place::default() };
        Some(Modifier { name: make::name("onLoadMore"), arguments, block: Some(block), place })
    }

    fn is_never(&self, e: &tree::Expr) -> bool {
        self.is_never_within(e, 8)
    }

    fn is_never_within(&self, e: &tree::Expr, depth: usize) -> bool {
        let is_never = |e: &tree::Expr| depth > 0 && self.is_never_within(e, depth - 1);
        match &e.kind {
            Old::Nil | Old::Bool(false) => return true,
            Old::Binary(BinaryOp::And, a, b) => return is_never(a) || is_never(b),
            Old::Binary(BinaryOp::Or, a, b) => return is_never(a) && is_never(b),
            Old::Choose(_, then, otherwise) => return is_never(then) && is_never(otherwise),
            _ => {}
        }
        let Some(crate::know::Use::Slot(at)) = self.know.used(e) else { return false };
        let slot = &self.know.slots[*at];
        let is_top_let = slot.kind == crate::know::SlotKind::State(tree::Word::Let);
        let items = &self.project.sources[slot.file].tree.items;
        self.never.contains(at)
            || is_top_let
                && items.iter().any(|item| match item {
                    tree::Item::State(it) => it.name.text == slot.name && is_never(&it.first),
                    _ => false,
                })
    }

    fn loading_action(&mut self, id: Option<Expr>, place: Place) -> Vec<Statement> {
        let handler = self.handler("loadMore");
        let Some(handler) = handler else {
            let what = "nothing on the page hears loadMore: send an event of the page's, or call the app here";
            self.ask(place, "a list that loads more", what);
            return Vec::new();
        };
        let arguments = if handler.names.is_empty() { Vec::new() } else { id.map(plain).into_iter().collect() };
        vec![Statement::Do(make::call(make::named(&self.handler_name("loadMore")), arguments))]
    }
}

pub struct ScrollEnd {
    calls: Vec<(*const tree::ViewCall, bool)>,
    names: Vec<String>,
    takes: bool,
}

impl ScrollEnd {
    fn has(&self, call: &tree::ViewCall) -> bool {
        self.calls.iter().any(|(last, _)| std::ptr::eq(*last, call))
    }

    fn is_hidden(&self, call: &tree::ViewCall) -> bool {
        self.calls.iter().any(|(last, is_hidden)| *is_hidden && std::ptr::eq(*last, call))
    }
}

fn asks_with(more: &Modifier, name: &str) -> bool {
    let values = more.arguments.iter().filter_map(|argument| match &argument.value {
        ArgumentValue::Value(e) => Some(Statement::Do(e.clone())),
        _ => None,
    });
    let mut all: Vec<Statement> = values.collect();
    if let Some(Block { body: BlockBody::Actions(body), .. }) = &more.block {
        all.extend(body.iter().cloned());
    }
    super::keyed::uses(&all, name)
}

fn is_path(call: &tree::ViewCall) -> bool {
    let is_shape = matches!(call.name.text.as_str(), "Rect" | "Rectangle");
    let has_data = call.arguments.iter().any(|a| a.label.is_none() || a.is("pathData"));
    is_shape && (has_data || call.modifiers.iter().any(|modifier| modifier.name.text == "pathData"))
}

fn renamed_item(e: Expr, item: &str) -> Expr {
    let kind = match e.kind {
        ExprKind::Name(name) if name == item => ExprKind::Name("item".into()),
        ExprKind::Member { of, name, optional } => {
            ExprKind::Member { of: Box::new(renamed_item(*of, item)), name, optional }
        }
        kind => kind,
    };
    Expr { kind, place: Place::default() }
}
