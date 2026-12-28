use loom_page::pointer::{ALT, COMMAND, CONTROL, SHIFT};
use loom_page::{ActionOp, BinaryOp, Builtin, Instr, NodeKind, Prop, PropKey, PropValue, Value};

use super::actions::{Before, Ops};
use super::checked::{self, Condition, Expr, Overlap, Target, Value as Written, View};
use super::modifiers::Set;
use super::scope::{Bound, Part, Scope};
use super::views::Held;
use super::{Result, Writer, later, too_long};
use crate::next::keys::Press;
use crate::next::mistake::Mistake;
use crate::next::place::Place;

const PAGE: &str = "#page";
const NEAR: i64 = 800;
const OF_A_FIELD: [&str; 6] = ["up", "down", "tab", "escape", "pageUp", "pageDown"];
const HELD: [(u32, &str); 3] = [(SHIFT, "shift"), (ALT, "option"), (CONTROL, "ctrl")];

pub(super) struct Changes<'a> {
    pub into: Option<(&'a Target, Scope<'a>)>,
    pub picked: Option<Vec<Instr>>,
    pub label: Option<Labeled>,
}

#[derive(Clone)]
pub(super) struct Labeled {
    pub is_on: Vec<Instr>,
    pub is_choice: bool,
}

pub(super) struct KeyTaken<'a> {
    press: Press,
    when: Option<(&'a Expr, Scope<'a>)>,
    action: &'a checked::Action,
    scope: Scope<'a>,
    field: Option<Value>,
    view: usize,
    shown: Vec<Branch<'a>>,
    place: Place,
}

#[derive(Clone)]
pub(super) struct Branch<'a> {
    pub conditions: Option<&'a [Condition]>,
    pub scope: Scope<'a>,
    pub is_then: bool,
}

pub(super) struct Loads<'a> {
    name: String,
    action: &'a checked::Action,
    scope: Scope<'a>,
    place: Place,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Rows {
    here: bool,
    given: bool,
}

fn local(index: i32) -> Part {
    Part::Code(vec![Instr::Local(index)])
}

fn is_held(held: i32, key: &str) -> Vec<Instr> {
    vec![Instr::Local(held), Instr::Push(Value::string(key)), Instr::Call(Builtin::Contains, 2)]
}

fn has_mod(held: i32) -> Vec<Instr> {
    let mut code = is_held(held, "ctrl");
    code.extend(is_held(held, "cmd"));
    code.push(Instr::Binary(BinaryOp::Or));
    code
}

fn keys(held: i32) -> Part {
    Part::Parts(vec![
        ("shift", Part::Code(is_held(held, "shift"))),
        ("mod", Part::Code(has_mod(held))),
        ("alt", Part::Code(is_held(held, "option"))),
    ])
}

fn tap(at: i32) -> (Vec<(&'static str, Part)>, i32) {
    let in_page = Part::Parts(vec![("x", local(at + 2)), ("y", local(at + 3))]);
    (vec![("x", local(at)), ("y", local(at + 1)), ("inPage", in_page), ("keys", keys(at + 4))], 5)
}

fn is_one_of(at: i32, words: [&str; 2]) -> Vec<Instr> {
    let mut code = Vec::new();
    for word in words {
        code.extend([Instr::Local(at), Instr::Push(Value::string(word)), Instr::Binary(BinaryOp::Eq)]);
    }
    code.push(Instr::Binary(BinaryOp::Or));
    code
}

impl<'a> Writer<'a> {
    pub(super) fn event(
        &mut self,
        kind: NodeKind,
        set: &Set<'a>,
        action: &'a checked::Action,
        scope: Scope<'a>,
        changes: Option<&Changes<'a>>,
        props: &mut Vec<Prop>,
    ) -> Result<()> {
        self.at = set.place;
        match set.name {
            "onKey" => return self.key(kind, set, action, scope, props),
            "onLoadMore" => return self.loads(kind, set, action, scope, props),
            "onChange" => return self.changed(Some((action, scope)), 0, changes, props),
            "onAccessibilityAction" => {
                if let Some(names) = self.given_code(set, "names")? {
                    props.push(Prop::new(PropKey::AccessibilityAction, self.settled(names)));
                }
            }
            _ if !set.given.is_empty() => {
                return Err(later(set.place, &format!(".{}({}:)", set.name, set.given[0].0)));
            }
            _ => {}
        }
        let mut scope = scope;
        let at = scope.count;
        let name = action.names.first().copied();
        let is_read = name.is_some_and(|name| super::actions::reads(&action.body, name) > 0);
        let whole = Part::Parts;
        let (key, part, count) = match set.name {
            "onTap" if kind == NodeKind::TextField => return Err(later(set.place, ".onTap on a field")),
            "onTap" | "onMenu" if !is_read => {
                (if set.name == "onTap" { PropKey::OnTap } else { PropKey::OnMenu }, Part::Missing, 0)
            }
            "onTap" | "onMenu" => {
                let (key, point) = match set.name {
                    "onTap" => (PropKey::OnTap, PropKey::TapPoint),
                    _ => (PropKey::OnMenu, PropKey::MenuPoint),
                };
                props.push(Prop::new(point, PropValue::Constant(Value::Bool(true))));
                let (parts, count) = tap(at);
                (key, whole(parts), count)
            }
            "onDoubleTap" => {
                let mut parts = vec![("x", local(at)), ("y", local(at + 1))];
                parts.extend(["inPage", "keys"].map(|name| (name, Part::Missing)));
                (PropKey::OnDoubleTap, whole(parts), 2)
            }
            "onLongPress" => {
                let parts = ["x", "y", "inPage", "keys"].map(|name| (name, Part::Missing));
                (PropKey::OnLongPress, whole(parts.to_vec()), 0)
            }
            "onPress" => {
                let parts = vec![("down", local(at)), ("x", local(at + 1)), ("y", local(at + 2))];
                (PropKey::OnPress, whole(parts), 3)
            }
            "onHover" => {
                let has_place = name.is_some_and(|name| !super::actions::reads_only(&action.body, name, "inside"));
                if has_place {
                    props.push(Prop::new(PropKey::HoverPoint, PropValue::Constant(Value::Bool(true))));
                }
                let parts = vec![("inside", local(at)), ("x", local(at + 1)), ("y", local(at + 2))];
                (PropKey::OnHover, whole(parts), if has_place { 3 } else { 1 })
            }
            "onDrag" => {
                let parts = ["dx", "dy", "ended", "x", "y"].iter().enumerate();
                let parts = parts.map(|(n, name)| (*name, local(at + n as i32))).collect();
                (PropKey::OnDrag, whole(parts), 5)
            }
            "onPinch" => {
                let scale = [Instr::Local(at), Instr::Push(Value::Int(1)), Instr::Binary(BinaryOp::Add)];
                let mut parts = vec![("scale", Part::Code(scale.to_vec()))];
                parts.extend([("x", local(at + 2)), ("y", local(at + 3)), ("ended", local(at + 1))]);
                (PropKey::OnMagnify, whole(parts), 5)
            }
            "onRotate" => {
                let parts =
                    vec![("degrees", local(at)), ("x", local(at + 2)), ("y", local(at + 3)), ("ended", local(at + 1))];
                (PropKey::OnRotate, whole(parts), 5)
            }
            "onScroll" => {
                let ended = Part::Code(is_one_of(at + 2, ["ended", "cancelled"]));
                let mut parts = vec![("dx", local(at)), ("dy", local(at + 1)), ("keys", keys(at + 8))];
                parts.extend([("precise", local(at + 7)), ("ended", ended)]);
                (PropKey::OnScroll, whole(parts), 9)
            }
            "onFocus" => (PropKey::OnFocus, whole(vec![("focused", local(at))]), 3),
            "onLink" => (PropKey::OnLink, local(at), 1),
            "onReveal" => (PropKey::OnReveal, local(at), 1),
            "onAccessibilityAction" => (PropKey::OnAccessibilityAction, local(at), 1),
            "onAccessibilityPress" => (PropKey::OnAccessibilityPress, Part::Missing, 0),
            "onSubmit" => (PropKey::OnTap, Part::Missing, 0),
            name => return Err(later(set.place, &format!(".{name}"))),
        };
        if let Some(name) = name {
            scope.bind(name, Bound::Event(part));
        }
        scope.count += count;
        let is_apart = action.overlap != Overlap::Together;
        let mut action = self.action(action, scope)?;
        if let Some(label) = changes.and_then(|changes| changes.label.as_ref()) {
            match key {
                PropKey::OnTap if label.is_choice && is_apart => {
                    return Err(later(set.place, ".onTap that runs one at a time on a radio button with a label"));
                }
                PropKey::OnTap if label.is_choice => action = self.unless_on(action, label),
                PropKey::OnAccessibilityPress => {
                    return Err(later(set.place, ".onAccessibilityPress on a control with a label"));
                }
                _ => {}
            }
        }
        props.push(Prop::new(key, PropValue::Action(action)));
        Ok(())
    }

    pub(super) fn changed(
        &mut self,
        heard: Option<(&'a checked::Action, Scope<'a>)>,
        count: i32,
        changes: Option<&Changes<'a>>,
        props: &mut Vec<Prop>,
    ) -> Result<()> {
        let at = heard.as_ref().map_or(count, |heard| heard.1.count);
        let is_apart = heard.as_ref().is_some_and(|heard| heard.0.overlap != Overlap::Together);
        let label = changes.and_then(|changes| changes.label.as_ref());
        if let (None, Some(Labeled { is_choice: false, .. })) = (&heard, label)
            && let Some((target, scope)) = changes.and_then(|changes| changes.into.as_ref())
            && let Some(slot) = self.slot_of(target, scope)
        {
            let action = self.intern_action(super::waits::together(vec![ActionOp::Toggle { slot }]));
            self.answers(action, label, props);
            return Ok(());
        }
        let mut before = self.flipped(label);
        let mut value = at;
        let mut now = Bound::Local(at);
        if let Some(changes) = changes {
            let is_kept = changes.into.is_some() || heard.as_ref().is_some_and(|heard| !heard.0.names.is_empty());
            if let Some(picked) = changes.picked.clone().filter(|_| is_kept) {
                before.names.push(self.kept(picked));
                value = at + 1;
                now = Bound::Local(value);
            }
            if let Some((target, scope)) = &changes.into {
                before.ops.push(self.put(target, &[], vec![Instr::Local(value)], &scope.at(value + 1))?);
            }
        }
        let action = match heard {
            Some((action, scope))
                if is_apart && (!before.ops.is_empty() || label.is_some_and(|label| label.is_choice)) =>
            {
                before.ops.push(self.emitted(action, scope, value)?);
                self.only(before)
            }
            Some((action, scope)) => {
                let mut scope = scope.afresh();
                if let Some(name) = action.names.first() {
                    scope.bind(*name, now);
                }
                scope.count = value + 1;
                self.action_after(before, action, scope)?
            }
            None if before.ops.is_empty() => return Ok(()),
            None => self.only(before),
        };
        self.answers(action, label, props);
        Ok(())
    }

    fn flipped(&mut self, label: Option<&Labeled>) -> Before {
        let mut before = Before::default();
        if let Some(label) = label {
            let mut now = label.is_on.clone();
            now.push(Instr::Unary(loom_page::UnaryOp::Not));
            before.names.push(self.kept(now));
        }
        before
    }

    fn answers(&mut self, action: i32, label: Option<&Labeled>, props: &mut Vec<Prop>) {
        let Some(label) = label else {
            return props.push(Prop::new(PropKey::OnChange, PropValue::Action(action)));
        };
        let action = if label.is_choice { self.unless_on(action, label) } else { action };
        props.push(Prop::new(PropKey::OnTap, PropValue::Action(action)));
    }

    fn unless_on(&mut self, action: i32, label: &Labeled) -> i32 {
        let cond = self.kept(label.is_on.clone());
        let otherwise = vec![ActionOp::Jump { action }];
        self.intern_action(super::waits::together(vec![ActionOp::IfElse { cond, then: Ops::new(), otherwise }]))
    }

    fn only(&mut self, before: Before) -> i32 {
        let mut ops: Ops = before.names.into_iter().map(|expr| ActionOp::Bind { expr }).collect();
        ops.extend(before.ops);
        self.intern_action(super::waits::together(ops))
    }

    fn emitted(&mut self, action: &'a checked::Action, scope: Scope<'a>, value: i32) -> Result<ActionOp> {
        if scope.row.is_some() {
            return Err(later(self.at, "A change of a control in a row that runs one at a time"));
        }
        let mut inside = scope.out_of_rows();
        if let Some(name) = action.names.first() {
            inside.push(*name);
        }
        let parameters = inside.count as usize;
        let index = self.action(action, inside)?;
        let name: std::rc::Rc<str> = self.handlers.len().to_string().into();
        self.add_handler(&name, parameters, index)?;
        let args = (0..parameters).map(|_| self.intern(vec![Instr::Local(value)])).collect();
        Ok(ActionOp::Emit { name, args })
    }

    pub(super) fn tapped(
        &mut self,
        set: &Set<'a>,
        action: &'a checked::Action,
        scope: Scope<'a>,
        changes: &Changes<'a>,
        props: &mut Vec<Prop>,
    ) -> Result<()> {
        let reads = |name: &super::checked::LocalId| super::actions::reads(&action.body, *name) > 0;
        if action.names.iter().any(reads) || !set.given.is_empty() {
            return Err(later(set.place, "Where a control that changes was tapped"));
        }
        let is_apart = action.overlap != Overlap::Together;
        let Some((target, from)) = &changes.into else { return Err(later(set.place, "This .onTap")) };
        let label = changes.label.as_ref();
        let mut before = self.flipped(label);
        let mut value = scope.count;
        if let Some(picked) = changes.picked.clone() {
            before.names.push(self.kept(picked));
            value += 1;
        }
        before.ops.push(self.put(target, &[], vec![Instr::Local(value)], &from.at(value + 1))?);
        let action = if is_apart {
            before.ops.push(self.emitted(action, scope, value)?);
            self.only(before)
        } else {
            self.action_after(before, action, scope.afresh().at(value + 1))?
        };
        self.answers(action, label, props);
        Ok(())
    }

    fn key(
        &mut self,
        kind: NodeKind,
        set: &Set<'a>,
        action: &'a checked::Action,
        scope: Scope<'a>,
        props: &mut Vec<Prop>,
    ) -> Result<()> {
        let Some((Written::Expr(key), from)) = set.get("key") else { return Err(later(set.place, "This key")) };
        let press = self.constant(key, from)?.and_then(|key| Press::read(key.as_str()?).ok());
        let press = press.ok_or_else(|| later(key.place, "A key that is worked out"))?;
        let is_letter = press.key.chars().nth(1).is_none();
        let types = is_letter && !press.has_mod && press.modifiers & (CONTROL | COMMAND) == 0;
        let is_told = if kind == NodeKind::TextField {
            is_letter || OF_A_FIELD.contains(&&*press.key)
        } else {
            press.key != "menu"
        };
        if types || !is_told {
            return Err(later(key.place, "This key here"));
        }
        let when = match set.get("when") {
            Some((Written::Expr(when), from)) => Some((when, from.out_of_rows())),
            _ => None,
        };
        let field = if kind == NodeKind::TextField {
            if scope.row.is_some() {
                return Err(later(set.place, ".onKey on a field in a row"));
            }
            let id = match props.iter().find(|prop| prop.key == PropKey::Id) {
                Some(Prop { value: PropValue::Constant(id), .. }) => id.clone(),
                Some(_) => return Err(later(set.place, ".onKey on a field whose id is worked out")),
                None => {
                    let id = Value::string(&format!("#field{}", self.keys.len()));
                    props.push(Prop::new(PropKey::Id, PropValue::Constant(id.clone())));
                    id
                }
            };
            Some(id)
        } else {
            if self.within > 0 || scope.row.is_some() {
                return Err(later(set.place, ".onKey on a view inside the page"));
            }
            if self.branches.iter().any(|branch| branch.conditions.is_none()) {
                return Err(later(set.place, ".onKey behind an if let or a switch"));
            }
            None
        };
        self.takes_tab |= field.is_none() && press.key == "tab";
        let (view, shown, place) = (self.visited, self.branches.clone(), set.place);
        self.keys.push(KeyTaken { press, when, action, scope: scope.out_of_rows(), field, view, shown, place });
        Ok(())
    }

    fn is_press(&mut self, key: &KeyTaken<'a>, held: i32) -> Result<Vec<Instr>> {
        let press = &key.press;
        let is_apart = |bit: u32| press.modifiers & bit != 0;
        let mut tests =
            vec![vec![Instr::Local(0), Instr::Push(Value::string(&press.key)), Instr::Binary(BinaryOp::Eq)]];
        let count = press.modifiers.count_ones() + u32::from(press.has_mod);
        tests.push(vec![
            Instr::Local(held),
            Instr::Call(Builtin::Count, 1),
            Instr::Push(Value::Int(i64::from(count))),
            Instr::Binary(BinaryOp::Eq),
        ]);
        tests.extend(HELD.into_iter().filter(|(bit, _)| is_apart(*bit)).map(|(_, name)| is_held(held, name)));
        if is_apart(COMMAND) {
            tests.push(is_held(held, "cmd"));
        }
        if press.has_mod {
            tests.push(has_mod(held));
        }
        for branch in &key.shown {
            let mut all = Vec::new();
            for condition in branch.conditions.unwrap_or_default() {
                if let Condition::Is(is) = condition {
                    all.push(self.code(is, &branch.scope.at(held + 1))?);
                }
            }
            let mut is_shown = self.all(all)?;
            if !branch.is_then {
                is_shown.push(Instr::Unary(loom_page::UnaryOp::Not));
            }
            tests.push(is_shown);
        }
        if let Some((when, scope)) = &key.when {
            tests.push(self.code(when, &scope.at(held + 1))?);
        }
        self.all(tests)
    }

    pub(super) fn key_handlers(&mut self, root: i32) -> Result<()> {
        let mut keys = std::mem::take(&mut self.keys);
        if keys.is_empty() {
            return Ok(());
        }
        let fields: Vec<_> = keys.iter().map(|key| (key.view, key.field.clone())).collect();
        for key in keys.iter_mut().filter(|key| key.field.is_some()) {
            if !fields.iter().any(|(view, field)| *view != key.view && *field == key.field) {
                key.shown.clear();
            } else if key.shown.iter().any(|branch| branch.conditions.is_none()) {
                return Err(later(key.place, ".onKey on two fields with one id behind an if let or a switch"));
            }
        }
        let has_field = self.nodes.iter().any(|node| node.kind == NodeKind::TextField);
        if keys.iter().any(|key| key.field.is_none()) {
            self.takes(".key", &keys, 1, false)?;
        }
        if !has_field {
            return Ok(());
        }
        self.fields_keep_return = keys.iter().any(|key| key.field.is_none() && key.press.key == "return");
        self.takes(".fieldKey", &keys, 3, true)?;
        let root = &mut self.nodes[root as usize];
        if root.prop(PropKey::Id).is_none() {
            let id = Prop::new(PropKey::Id, PropValue::Constant(Value::string(PAGE)));
            *root = loom_page::Node::new(
                root.kind,
                root.props.iter().cloned().chain([id]).collect(),
                root.children.to_vec(),
            );
        }
        Ok(())
    }

    fn handler_of(&mut self, name: &str, parameters: usize, ops: Ops) -> Result<()> {
        self.fits(&ops)?;
        let action = self.intern_action(super::waits::together(ops));
        self.add_handler(name, parameters, action)
    }

    fn takes(&mut self, name: &str, keys: &[KeyTaken<'a>], held: i32, in_field: bool) -> Result<()> {
        let pass = vec![ActionOp::Host { function: self.app_function("ui.pass"), args: Vec::new() }];
        let (own, page): (Vec<_>, Vec<_>) = keys.iter().partition(|key| key.field.is_some());
        let keys: Vec<&KeyTaken> = own.into_iter().filter(|_| in_field).chain(page).collect();
        let mut tests = Vec::with_capacity(keys.len());
        for key in &keys {
            let mut test = self.is_press(key, held)?;
            if let Some(id) = &key.field {
                let is_field = vec![Instr::Local(1), Instr::Push(id.clone()), Instr::Binary(BinaryOp::Eq)];
                test = self.all(vec![is_field, test])?;
            }
            tests.push(test);
        }
        let ops = match &keys[..] {
            [key] => {
                let then = self.taken(key, held + 1)?;
                let cond = self.kept(tests.remove(0));
                vec![ActionOp::IfElse { cond, then, otherwise: pass }]
            }
            _ => {
                let mut which = vec![Instr::Push(Value::Int(0))];
                for (n, test) in tests.into_iter().enumerate().rev() {
                    which = self.one_of(test, vec![Instr::Push(Value::Int(n as i64 + 1))], which)?;
                    if which.len() > super::expressions::LONGEST_CODE {
                        return Err(too_long(keys[n].place));
                    }
                }
                let mut ops = vec![ActionOp::Bind { expr: self.kept(which) }];
                ops.push(ActionOp::IfElse { cond: self.is_number(held + 1, 0), then: pass, otherwise: Ops::new() });
                for (n, key) in (1..).zip(&keys) {
                    let then = self.taken(key, held + 2)?;
                    ops.push(ActionOp::IfElse { cond: self.is_number(held + 1, n), then, otherwise: Ops::new() });
                }
                ops
            }
        };
        self.handler_of(name, held as usize + 1, ops)
    }

    fn is_number(&mut self, local: i32, n: i64) -> i32 {
        self.intern(vec![Instr::Local(local), Instr::Push(Value::Int(n)), Instr::Binary(BinaryOp::Eq)])
    }

    fn taken(&mut self, key: &KeyTaken<'a>, count: i32) -> Result<Ops> {
        let mut scope = key.scope.at(count);
        if let Some(name) = key.action.names.first() {
            scope.bind(*name, Bound::Event(Part::Parts(vec![("repeated", Part::Missing)])));
        }
        let ops = self.run(key.action, scope)?;
        self.at = key.place;
        Ok(ops)
    }

    fn run(&mut self, action: &'a checked::Action, scope: Scope<'a>) -> Result<Ops> {
        let index = self.action(action, scope)?;
        if action.overlap == Overlap::Together {
            return Ok(match &self.actions[index as usize].ops[..] {
                ops if !self.is_split(action) => ops.to_vec(),
                _ => vec![ActionOp::Jump { action: index }],
            });
        }
        let name: std::rc::Rc<str> = self.handlers.len().to_string().into();
        self.add_handler(&name, 0, index)?;
        Ok(vec![ActionOp::Emit { name, args: Vec::new() }])
    }

    fn loads(
        &mut self,
        kind: NodeKind,
        set: &Set<'a>,
        action: &'a checked::Action,
        scope: Scope<'a>,
        props: &mut Vec<Prop>,
    ) -> Result<()> {
        if let Some((Written::Expr(end), from)) = set.get("end")
            && self.constant(end, from)?.as_ref().and_then(Value::as_str) != Some("bottom")
        {
            return Err(later(end.place, ".onLoadMore at the start"));
        }
        if matches!(kind, NodeKind::Hlist | NodeKind::Hscroll) {
            return Err(later(set.place, ".onLoadMore on what scrolls sideways"));
        }
        let count = self.rows.take().ok_or_else(|| later(set.place, ".onLoadMore on a list without a for in it"))?;
        let name = format!("#more{}", self.loads.len());
        let mut fields = vec![("id", vec![Instr::Push(Value::string(&name))])];
        let near = self.given_code(set, "within")?;
        fields.push(("threshold", near.unwrap_or_else(|| vec![Instr::Push(Value::Int(NEAR))])));
        let when = match set.get("when") {
            Some((Written::Expr(when), from)) if count.is_empty() => Some(self.code(when, &from.afresh())?),
            _ => self.given_code(set, "when")?,
        };
        if count.is_empty() && !matches!(when.as_deref(), Some(when) if !matches!(when, [Instr::Push(_)])) {
            let why = "On a `ScrollView`, `.onLoadMore` has to know when there is more to load";
            return Err(Box::new(
                Mistake::error(set.place, why).help("Write `when: hasMore && !loading`, or the like"),
            ));
        }
        if let Some(mut when) = when {
            when.push(Instr::Unary(loom_page::UnaryOp::Not));
            fields.push(("loading", when));
        }
        if !count.is_empty() {
            fields.push(("token", count));
        }
        if scope.row.is_some() {
            return Err(later(set.place, ".onLoadMore on a list in a row"));
        }
        props.push(Prop::new(PropKey::LoadMore, self.gathered(fields)));
        self.loads.push(Loads { name, action, scope: scope.out_of_rows(), place: set.place });
        Ok(())
    }

    pub(super) fn load_handler(&mut self) -> Result<()> {
        let loads = std::mem::take(&mut self.loads);
        let mut ops = Ops::new();
        for more in &loads {
            let then = self.run(more.action, more.scope.at(1))?;
            self.at = more.place;
            let test = vec![Instr::Local(0), Instr::Push(Value::string(&more.name)), Instr::Binary(BinaryOp::Eq)];
            ops.push(ActionOp::IfElse { cond: self.kept(test), then, otherwise: Ops::new() });
        }
        if loads.is_empty() { Ok(()) } else { self.handler_of(".loadMore", 1, ops) }
    }

    pub(super) fn count_of_rows(
        &mut self,
        views: &'a [View],
        guard: &[Vec<Instr>],
        scope: &mut Scope<'a>,
        held: &mut Held,
    ) -> Result<Option<Vec<Instr>>> {
        let mut all: Option<Vec<Instr>> = None;
        for view in views {
            let counts = match view {
                View::Let(one) => {
                    let from = scope.clone();
                    self.name_value_if(guard, one.local, &one.value, &from, scope, held)?;
                    self.listed.push((one.local, scope.component()));
                    continue;
                }
                View::For { each, .. } if !self.gives_rows(&each.body, scope) => {
                    let list = if self.is_plain(&each.list, scope) {
                        self.code(&each.list, scope)?
                    } else {
                        let list = self.code(&each.list, scope)?;
                        let list = self.guarded(&mut guard.to_vec(), list, Value::list(Vec::new()))?;
                        held.hold(self.kept(list), each.list.place)?;
                        self.lists.push((std::ptr::from_ref(each), scope.component(), scope.count));
                        scope.count += 1;
                        vec![Instr::Local(scope.count - 1)]
                    };
                    let mut count = list;
                    count.push(Instr::Call(Builtin::Count, 1));
                    vec![self.guarded(&mut guard.to_vec(), count, Value::Int(0))?]
                }
                View::If(branch) if self.gives_rows(std::slice::from_ref(view), scope) => {
                    let mut tests = Vec::new();
                    for condition in &branch.conditions {
                        let Condition::Is(is) = condition else {
                            return Err(later(branch.place, ".onLoadMore on rows behind an if let"));
                        };
                        tests.push(self.code(is, scope)?);
                    }
                    let is = self.all(tests)?;
                    let mut not = is.clone();
                    not.push(Instr::Unary(loom_page::UnaryOp::Not));
                    let mut counts = Vec::new();
                    for (test, views) in [(is, &branch.then), (not, &branch.otherwise)] {
                        let guard = [guard, &[test]].concat();
                        counts.extend(self.count_of_rows(views, &guard, scope, held)?);
                    }
                    counts
                }
                _ if self.gives_rows(std::slice::from_ref(view), scope) => {
                    return Err(later(super::views::place(view), ".onLoadMore on a list whose rows come from this"));
                }
                _ => continue,
            };
            for count in counts {
                all = Some(match all {
                    Some(mut all) => {
                        super::actions::append(&mut all, count);
                        all.push(Instr::Binary(BinaryOp::Add));
                        all
                    }
                    None => count,
                });
            }
        }
        Ok(all)
    }

    fn gives_rows(&mut self, views: &'a [View], scope: &Scope<'a>) -> bool {
        let rows = self.rows_in(views);
        rows.here
            || rows.given
                && scope.inside.as_ref().is_some_and(|inside| {
                    let slots = inside.used.slots.iter().flatten().map(|block| &block.views[..]);
                    slots.chain([&inside.used.content[..]]).any(|views| self.gives_rows(views, &inside.user))
                })
    }

    fn rows_in(&mut self, views: &'a [View]) -> Rows {
        let mut rows = Rows::default();
        for view in views {
            let mut join = |more: Rows| rows = Rows { here: rows.here || more.here, given: rows.given || more.given };
            match view {
                View::For { .. } => join(Rows { here: true, given: false }),
                View::Let(_) => {}
                View::BuiltIn(view) if view.name == "Group" => {
                    view.block.iter().for_each(|block| join(self.rows_in(&block.views)));
                }
                View::BuiltIn(_) => {}
                View::If(branch) => {
                    [&branch.then, &branch.otherwise].iter().for_each(|views| join(self.rows_in(views)))
                }
                View::Switch(switch) => {
                    let bodies = switch.cases.iter().map(|case| &case.body).chain(&switch.otherwise);
                    bodies.for_each(|views| join(self.rows_in(views)));
                }
                View::Content(_) => join(Rows { here: false, given: true }),
                View::Slot { otherwise, .. } => {
                    join(Rows { here: false, given: true });
                    join(self.rows_in(otherwise));
                }
                View::Component(used) => {
                    let of = used.component.0 as usize;
                    let own = self.known_rows.get(&of).copied().unwrap_or_else(|| {
                        let page = self.page;
                        let own = self.rows_in(&page.component(used.component).views);
                        self.known_rows.insert(of, own);
                        own
                    });
                    join(Rows { here: own.here, given: false });
                    if own.given {
                        let slots = used.slots.iter().flatten().map(|block| &block.views[..]);
                        slots.chain([&used.content[..]]).for_each(|views| join(self.rows_in(views)));
                    }
                }
            }
        }
        rows
    }

    pub(super) fn moved(
        &mut self,
        each: &'a checked::For<View>,
        action: &'a checked::Action,
        scope: &Scope<'a>,
    ) -> Result<i32> {
        if let (Some(key), Some(index)) = (&each.key, each.index)
            && super::measure::uses(key, index) > 0
        {
            return Err(later(key.place, "A key made of a row's number, in a list whose rows move"));
        }
        let at = scope.count;
        let mut inside = scope.clone();
        inside.count = at + 2;
        if let Some(name) = action.names.first() {
            let keys = Part::Parts(vec![("key", local(at + 2)), ("before", local(at + 3))]);
            inside.bind(*name, Bound::Event(keys));
            inside.count = at + 4;
        }
        self.action(action, inside)
    }
}
