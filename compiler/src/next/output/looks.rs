use std::collections::HashSet;
use std::{mem, ptr};

use loom_page::{BinaryOp, Builtin, Instr, Prop, PropKey, PropValue, Value};

use super::actions::append;
use super::checked::{Expr, ExprKind, Given as Part, Type, Value as Written};
use super::expressions::record;
use super::made::given;
use super::modifiers::Set;
use super::scope::{Bound, Scope};
use super::{Result, Writer, later};
use crate::next::place::Place;

const SIDES: [&str; 4] = ["top", "bottom", "leading", "trailing"];
const CORNERS: [(&str, [&str; 2]); 2] =
    [("top", ["topLeading", "topTrailing"]), ("bottom", ["bottomLeading", "bottomTrailing"])];
const EACH_CORNER: [&str; 4] = ["topLeading", "topTrailing", "bottomLeading", "bottomTrailing"];
const SCALED: f64 = 0.6;
const CHECKED: [&str; 2] = ["checkBox", "switch"];
const SAYS_A_STATE: [&str; 3] = ["checkBox", "switch", "radioButton"];

pub(super) type Fields = Vec<(&'static str, Vec<Instr>)>;

#[derive(Default)]
struct Moves {
    fades: bool,
    scale: Option<f64>,
    slide: Option<(&'static str, Option<f64>)>,
}

impl Moves {
    fn name(&self, comes: bool) -> Option<String> {
        let fade = if self.fades { "Fade" } else { "" };
        Some(match (self.scale, self.slide) {
            (None, None) if self.fades => "fade".into(),
            (None, None) => "none".into(),
            (Some(scale), None) => format!("{}@{scale}", if comes { "grow" } else { "shrink" }),
            (None, Some((side, None))) => format!("{side}{fade}"),
            (None, Some((side, Some(by)))) => format!("{side}{fade}@{by}"),
            (Some(_), Some(_)) => return None,
        })
    }

    fn is_only_fade(&self) -> bool {
        self.fades && self.scale.is_none() && self.slide.is_none()
    }
}

fn delay(curve: &Value) -> Option<Value> {
    curve.as_record()?.get("delay").filter(|delay| delay.as_double() != Some(0.0)).cloned()
}

fn push(value: impl Into<Value>) -> Vec<Instr> {
    vec![Instr::Push(value.into())]
}

fn may_be_checked(roles: Option<&[String]>) -> bool {
    roles.is_none_or(|roles| roles.iter().any(|role| CHECKED.contains(&&**role)))
}

impl<'a> Writer<'a> {
    pub(super) fn look(&mut self, set: &Set<'a>, props: &mut Vec<Prop>) -> Result<bool> {
        match set.name {
            "background" => self.paints(
                set,
                &[("paint", PropKey::Background), ("hover", PropKey::HoverColor), ("press", PropKey::PressColor)],
                Some(PropKey::Gradient),
                props,
            )?,
            "foreground" => self.paints(
                set,
                &[("paint", PropKey::Foreground), ("hover", PropKey::HoverTint), ("press", PropKey::PressTint)],
                None,
                props,
            )?,
            "fill" => self.paints(set, &[("paint", PropKey::Background)], Some(PropKey::Gradient), props)?,
            "border" => self.border(set, props)?,
            "stroke" => self.stroke(set, props)?,
            "cornerRadius" => self.corners(set, props)?,
            "shadow" => {
                let mut fields = Fields::new();
                for name in ["color", "radius", "x", "y"] {
                    fields.push((name, self.given_code(set, name)?.unwrap_or_else(|| push(Value::Int(0)))));
                }
                fields.push(("opacity", push(Value::Int(1))));
                props.push(Prop::new(PropKey::ShadowStyle, self.gathered(fields)));
            }
            "sticky" => props.push(Prop::new(PropKey::Sticky, PropValue::Constant(Value::Bool(true)))),
            "lineHeight" => self.line_height(set, props)?,
            "contentInsets" => {
                let sides = self.written_fields(set, &["top", "bottom"])?;
                props.push(Prop::new(PropKey::ContentInsets, self.gathered(sides)));
            }
            "scrollBar" => {
                if let Some(mut shown) = self.given_code(set, "shown")? {
                    shown.extend([Instr::Push(Value::string("hidden")), Instr::Binary(BinaryOp::Ne)]);
                    props.push(Prop::new(PropKey::ScrollIndicators, self.settled(shown)));
                }
                let sides = self.written_fields(set, &["top", "bottom"])?;
                if !sides.is_empty() {
                    props.push(Prop::new(PropKey::ScrollerInsets, self.gathered(sides)));
                }
            }
            "movable" => {
                let mut is = self.given_code(set, "condition")?.unwrap_or_else(|| push(Value::Bool(true)));
                is.push(Instr::Unary(loom_page::UnaryOp::Not));
                props.push(Prop::new(PropKey::MoveDisabled, self.settled(is)));
            }
            "moveHandle" => {
                let is = self.given_code(set, "condition")?.unwrap_or_else(|| push(Value::Bool(true)));
                props.push(Prop::new(PropKey::MoveHandle, self.settled(is)));
            }
            "reveal" => {
                let names: Vec<&'static str> = set.given.iter().map(|given| given.0).collect();
                let fields = self.written_fields(set, &names)?;
                props.push(Prop::new(PropKey::Reveal, self.gathered(fields)));
            }
            "geometry" => {
                let slot = match set.get("frame") {
                    Some((Written::Binding(target), scope)) => self.slot_of(target, scope),
                    _ => None,
                };
                let slot = slot.ok_or_else(|| later(set.place, "A frame in a part of a state"))?;
                self.the_engine_writes.push(slot);
                props.push(Prop::new(PropKey::GeometryBinding, PropValue::Constant(Value::Int(i64::from(slot)))));
            }
            "animation" => {
                let key = match self.word_of(set, "for")?.as_deref() {
                    Some("all") => PropKey::Animation,
                    Some("color") => PropKey::ColorAnimation,
                    _ => return Err(later(set.place, "An animation of one kind that is worked out")),
                };
                let curve = self.given_code(set, "curve")?.unwrap_or_default();
                props.push(Prop::new(key, self.settled(curve)));
            }
            "keyframes" => self.keyframes(set, props)?,
            "transition" => self.transition(set, props)?,
            "contentAnimation" => self.content_animation(set)?,
            "accessibility" if set.get("hidden").or(set.get("selected")).is_some() => {
                return self.accessibility(set, props);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub(super) fn given_code(&mut self, set: &Set<'a>, name: &str) -> Result<Option<Vec<Instr>>> {
        match set.get(name) {
            Some((Written::Expr(value), scope)) => self.code(value, scope).map(Some),
            Some((Written::Binding(_), _)) => Err(later(set.place, "This binding")),
            None => Ok(None),
        }
    }

    fn written_fields(&mut self, set: &Set<'a>, names: &[&'static str]) -> Result<Fields> {
        let mut fields = Fields::new();
        for name in names {
            if let Some(code) = self.given_code(set, name)? {
                fields.push((name, code));
            }
        }
        Ok(fields)
    }

    pub(super) fn gathered_code(&mut self, fields: Fields) -> Vec<Instr> {
        let names: Vec<&str> = fields.iter().map(|field| field.0).collect();
        let mut code = Vec::new();
        fields.into_iter().for_each(|(_, field)| append(&mut code, field));
        code.push(record(&names));
        code
    }

    pub(super) fn gathered(&mut self, fields: Fields) -> PropValue {
        let code = self.gathered_code(fields);
        self.settled(code)
    }

    fn word_of(&mut self, set: &Set<'a>, name: &str) -> Result<Option<String>> {
        let Some((Written::Expr(value), scope)) = set.get(name) else { return Ok(None) };
        Ok(self.constant(value, scope)?.and_then(|value| value.as_str().map(str::to_owned)))
    }

    pub(super) fn resolved(&self, e: &'a Expr, scope: &Scope<'a>) -> (&'a Expr, Scope<'a>) {
        match &e.kind {
            ExprKind::Widen(of) => self.resolved(of, scope),
            ExprKind::Constant(id) => self.resolved(&self.page.constant(*id).value, &Scope::empty().at(scope.count)),
            ExprKind::Local(local) => match scope.bound(*local) {
                Some(Bound::Given(e, from) | Bound::Held(_, e, from) | Bound::Follows(_, e, from)) => {
                    self.resolved(e, &from.at(scope.count))
                }
                _ => (e, scope.clone()),
            },
            _ => (e, scope.clone()),
        }
    }

    pub(super) fn is_color(&self, e: &'a Expr, scope: &Scope<'a>) -> bool {
        let (e, scope) = self.resolved(e, scope);
        *e.ty.unwrapped() == Type::Color
            || match &e.kind {
                ExprKind::Make { given, .. } => given.is_empty(),
                ExprKind::Nil => true,
                ExprKind::Choose { then, otherwise, .. } => {
                    self.is_color(then, &scope) && self.is_color(otherwise, &scope)
                }
                ExprKind::Switch(switch) => {
                    let bodies = switch.cases.iter().map(|case| &case.body);
                    bodies.chain(&switch.otherwise).all(|body| self.is_color(body, &scope))
                }
                _ => false,
            }
    }

    fn paints(
        &mut self,
        set: &Set<'a>,
        keys: &[(&str, PropKey)],
        gradient: Option<PropKey>,
        props: &mut Vec<Prop>,
    ) -> Result<()> {
        for &(name, key) in keys {
            let Some((Written::Expr(paint), scope)) = set.get(name) else { continue };
            if gradient.is_some() && name == "paint" {
                let (written, inside) = self.resolved(paint, scope);
                if let ExprKind::Make { choice: Some("material"), given } = &written.kind {
                    self.material(given, &inside, key, props)?;
                    continue;
                }
            }
            let value = self.value(paint, scope)?;
            if !self.is_color(paint, scope) {
                let Some(gradient) = gradient.filter(|_| name == "paint") else {
                    return Err(later(paint.place, "A gradient here"));
                };
                props.push(Prop::new(gradient, value.clone()));
                if matches!(self.resolved(paint, scope).0.kind, ExprKind::Make { .. }) {
                    continue;
                }
            }
            props.push(Prop::new(key, value));
        }
        Ok(())
    }

    fn border(&mut self, set: &Set<'a>, props: &mut Vec<Prop>) -> Result<()> {
        let colors =
            [("paint", PropKey::BorderColor), ("hover", PropKey::HoverBorder), ("press", PropKey::PressBorder)];
        self.paints(set, &colors, None, props)?;
        let width = self.given_code(set, "width")?;
        if SIDES.iter().any(|side| set.get(side).is_some()) {
            let mut sides = Fields::new();
            for side in SIDES {
                if let Some(code) = self.given_code(set, side)?.or_else(|| width.clone()) {
                    sides.push((side, code));
                }
            }
            props.push(Prop::new(PropKey::BorderSides, self.gathered(sides)));
        } else {
            let width = width.unwrap_or_else(|| push(Value::Int(1)));
            props.push(Prop::new(PropKey::BorderWidth, self.settled(width)));
        }
        if let Some(background) = self.given_code(set, "background")? {
            props.push(Prop::new(PropKey::BorderBackground, self.settled(background)));
        }
        Ok(())
    }

    fn material(&mut self, written: &'a [Part], scope: &Scope<'a>, key: PropKey, props: &mut Vec<Prop>) -> Result<()> {
        let (Some(name), Some(otherwise)) = (given(written, "name"), given(written, "else")) else {
            return Err(later(self.at, "This material"));
        };
        if !self.is_color(otherwise, scope) {
            return Err(later(otherwise.place, "A material that gives way to more than a color"));
        }
        let name = self.code(name, scope)?;
        props.push(Prop::new(PropKey::Backdrop, self.gathered(vec![("material", name)])));
        props.push(Prop::new(key, self.value(otherwise, scope)?));
        Ok(())
    }

    fn stroke(&mut self, set: &Set<'a>, props: &mut Vec<Prop>) -> Result<()> {
        let is_path = props.iter().any(|prop| prop.key == PropKey::PathData);
        self.paints(set, &[("paint", PropKey::BorderColor)], None, props)?;
        let width = self.given_code(set, "width")?.unwrap_or_else(|| push(Value::Int(1)));
        props.push(Prop::new(PropKey::BorderWidth, self.settled(width)));
        if set.get("from").is_some() || set.get("to").is_some() {
            if !is_path {
                return Err(later(set.place, "A part of the line around this shape"));
            }
            let start = self.given_code(set, "from")?.unwrap_or_else(|| push(Value::Int(0)));
            let end = self.given_code(set, "to")?.unwrap_or_else(|| push(Value::Int(1)));
            props.push(Prop::new(PropKey::Stroke, self.gathered(vec![("start", start), ("end", end)])));
        }
        let refused = |place| Err(later(place, "A dash of more than two numbers"));
        if let Some((Written::Expr(dash), scope)) = set.get("dash")
            && let Some(place) = self.longer_than_two(dash, scope, &mut HashSet::new())
        {
            return refused(place);
        }
        for (name, key) in [("cap", PropKey::LineCap), ("join", PropKey::LineJoin), ("dash", PropKey::Dash)] {
            if let Some(code) = self.given_code(set, name)? {
                let value = self.settled(code);
                if let (PropKey::Dash, PropValue::Constant(dash)) = (key, &value)
                    && let Some((Written::Expr(e), _)) = set.get(name)
                    && is_long_dash(dash)
                {
                    return refused(e.place);
                }
                props.push(Prop::new(key, value));
            }
        }
        Ok(())
    }

    fn longer_than_two(&self, e: &'a Expr, scope: &Scope<'a>, seen: &mut HashSet<*const Expr>) -> Option<Place> {
        let (e, scope) = self.resolved(e, scope);
        if !seen.insert(ptr::from_ref(e)) {
            return None;
        }
        match &e.kind {
            ExprKind::List(all) => (all.len() > 2).then_some(e.place),
            ExprKind::Local(local) => match scope.bound(*local) {
                Some(Bound::Fixed(dash)) if is_long_dash(&dash) => Some(e.place),
                _ => None,
            },
            ExprKind::Choose { then, otherwise, .. } => {
                self.longer_than_two(then, &scope, seen).or_else(|| self.longer_than_two(otherwise, &scope, seen))
            }
            ExprKind::Switch(switch) => {
                let mut bodies = switch.cases.iter().map(|case| &case.body).chain(&switch.otherwise);
                bodies.find_map(|body| self.longer_than_two(body, &scope, seen))
            }
            _ => None,
        }
    }

    fn corners(&mut self, set: &Set<'a>, props: &mut Vec<Prop>) -> Result<()> {
        let is_record = match set.get("all") {
            Some((Written::Expr(all), scope)) => {
                *self.resolved(all, scope).0.ty.unwrapped() == Type::BuiltIn("Corners")
            }
            _ => false,
        };
        let all = self.given_code(set, "all")?;
        let mut corners = Fields::new();
        for corner in EACH_CORNER {
            let side = CORNERS.iter().find(|(_, corners)| corners.contains(&corner)).map_or("", |side| side.0);
            let code = match self.given_code(set, corner)? {
                Some(code) => Some(code),
                None => self.given_code(set, side)?,
            };
            corners.extend(code.map(|code| (corner, code)));
        }
        if corners.is_empty() {
            let key = if is_record { PropKey::Corners } else { PropKey::CornerRadius };
            let all = all.unwrap_or_else(|| push(Value::Int(0)));
            props.push(Prop::new(key, self.settled(all)));
            return Ok(());
        }
        if let (true, Some(mut code)) = (is_record, all.clone()) {
            let over = self.gathered_code(corners);
            append(&mut code, over);
            code.push(Instr::Call(Builtin::MergeRecord, 2));
            props.push(Prop::new(PropKey::Corners, self.settled(code)));
            return Ok(());
        }
        if let Some(all) = all {
            corners.insert(0, ("all", all));
        }
        props.push(Prop::new(PropKey::Corners, self.gathered(corners)));
        Ok(())
    }

    fn line_height(&mut self, set: &Set<'a>, props: &mut Vec<Prop>) -> Result<()> {
        let Some((Written::Expr(height), scope)) = set.get("height") else { return Ok(()) };
        let (written, from) = self.resolved(height, scope);
        if *written.ty.unwrapped() != Type::Percent {
            let points = self.value(height, scope)?;
            props.push(Prop::new(PropKey::LineHeightPoints, points));
            return Ok(());
        }
        let value = self.part_of_whole(written, &from)?;
        props.push(Prop::new(PropKey::LineHeight, value));
        Ok(())
    }

    fn keyframes(&mut self, set: &Set<'a>, props: &mut Vec<Prop>) -> Result<()> {
        let names = ["scale", "opacity", "rotation", "x", "y", "background", "foreground", "times", "duration"];
        let mut fields = self.written_fields(set, &names)?;
        if let Some((Written::Expr(curve), scope)) = set.get("curve") {
            let known = self.constant(curve, scope)?;
            if let Some(delay) = known.as_ref().and_then(delay) {
                fields.push(("delay", push(delay)));
            }
            let shape = match known {
                Some(Value::Record(curve)) if curve.get("response").is_some() || curve.get("curve").is_some() => {
                    curve.get("curve").cloned()
                }
                Some(_) => Some(Value::string("default")),
                None => None,
            };
            fields.push(("curve", push(shape.ok_or_else(|| later(curve.place, "Keyframes with this curve"))?)));
        }
        if let Some((Written::Expr(times), scope)) = set.get("repeat") {
            let is_word = matches!(self.resolved(times, scope).0.kind, ExprKind::Make { .. });
            let times = if is_word { push(Value::Bool(true)) } else { self.code(times, scope)? };
            fields.push(("repeat", times));
        }
        if let Some(reverses) = self.given_code(set, "reverses")? {
            fields.push(("autoreverse", reverses));
        }
        if let Some(restart) = self.given_code(set, "restart")? {
            fields.push(("restart", restart));
        }
        props.push(Prop::new(PropKey::Keyframes, self.gathered(fields)));
        Ok(())
    }

    fn accessibility(&mut self, set: &Set<'a>, props: &mut Vec<Prop>) -> Result<bool> {
        let role = self.given_code(set, "role")?.unwrap_or_else(|| push(Value::Null));
        if let Some(selected) = self.given_code(set, "selected")? {
            let roles = self.roles(set, &role);
            if set.get("value").is_some() {
                let place = set.last_of(&["role", "value", "selected"]);
                let Some(roles) = &roles else {
                    return Err(later(place, "value: beside selected: with a role that is worked out"));
                };
                if let Some(role) = roles.iter().find(|role| SAYS_A_STATE.contains(&&***role)) {
                    return Err(later(place, &format!("value: beside selected: on a {role}")));
                }
            }
            let is_checked = if may_be_checked(roles.as_deref()) { self.is_checked(&role) } else { push(false) };
            self.checked_or_selected(&is_checked, &selected, props)?;
        }
        let rest = [
            ("label", PropKey::AccessibilityLabel),
            ("value", PropKey::AccessibilityValue),
            ("hint", PropKey::AccessibilityHelp),
        ];
        for (name, key) in rest {
            if let Some(code) = self.given_code(set, name)? {
                props.push(Prop::new(key, self.settled(code)));
            }
        }
        let mut code = role;
        if let Some(hidden) = self.given_code(set, "hidden")? {
            let role = mem::replace(&mut code, hidden);
            self.choose(
                0,
                &mut code,
                |_, code| {
                    code.push(Instr::Push(Value::string("none")));
                    Ok(())
                },
                |_, code| {
                    append(code, role);
                    Ok(())
                },
            )?;
        }
        self.push_unless_null(PropKey::AccessibilityRole, code, props);
        Ok(true)
    }

    pub(super) fn may_be_checked(&mut self, set: &Set<'a>) -> Result<bool> {
        let Some(role) = self.given_code(set, "role")? else { return Ok(false) };
        Ok(may_be_checked(self.roles(set, &role).as_deref()))
    }

    fn roles(&mut self, set: &Set<'a>, role: &[Instr]) -> Option<Vec<String>> {
        if let Some(role) = self.folded(role) {
            return Some(role.as_str().map(str::to_owned).into_iter().collect());
        }
        let Some((Written::Expr(role), scope)) = set.get("role") else { return None };
        let mut roles = Vec::new();
        self.written_roles(role, scope, &mut roles).then_some(roles)
    }

    fn written_roles(&self, e: &'a Expr, scope: &Scope<'a>, roles: &mut Vec<String>) -> bool {
        let (e, scope) = self.resolved(e, scope);
        match &e.kind {
            ExprKind::Nil => true,
            ExprKind::Make { choice: Some(role), .. } => {
                roles.push((*role).to_owned());
                true
            }
            ExprKind::Choose { then, otherwise, .. } => {
                self.written_roles(then, &scope, roles) && self.written_roles(otherwise, &scope, roles)
            }
            ExprKind::Switch(switch) => {
                let mut bodies = switch.cases.iter().map(|case| &case.body).chain(&switch.otherwise);
                bodies.all(|body| self.written_roles(body, &scope, roles))
            }
            _ => false,
        }
    }

    fn is_checked(&mut self, role: &[Instr]) -> Vec<Instr> {
        let mut code = Vec::new();
        for (i, name) in CHECKED.into_iter().enumerate() {
            append(&mut code, role.to_vec());
            code.extend([Instr::Push(Value::string(name)), Instr::Binary(BinaryOp::Eq)]);
            if i > 0 {
                code.push(Instr::Binary(BinaryOp::Or));
            }
        }
        self.folded(&code).map_or(code, push)
    }

    fn checked_or_selected(&mut self, is_checked: &[Instr], selected: &[Instr], props: &mut Vec<Prop>) -> Result<()> {
        let null = || push(Value::Null);
        for (key, checked, other) in [
            (PropKey::AccessibilityValue, selected.to_vec(), null()),
            (PropKey::AccessibilitySelected, null(), selected.to_vec()),
        ] {
            let mut code = is_checked.to_vec();
            self.choose(
                0,
                &mut code,
                |_, code| {
                    append(code, checked);
                    Ok(())
                },
                |_, code| {
                    append(code, other);
                    Ok(())
                },
            )?;
            self.push_unless_null(key, code, props);
        }
        Ok(())
    }

    fn push_unless_null(&mut self, key: PropKey, code: Vec<Instr>, props: &mut Vec<Prop>) {
        let value = self.settled(code);
        if !matches!(value, PropValue::Constant(Value::Null)) {
            props.push(Prop::new(key, value));
        }
    }

    fn content_animation(&mut self, set: &Set<'a>) -> Result<()> {
        let Some((Written::Expr(curve), scope)) = set.get("curve") else { return Ok(()) };
        let seconds = match self.constant(curve, scope)? {
            Some(known) if delay(&known).is_none() => known
                .as_record()
                .filter(|curve| curve.get("curve").and_then(Value::as_str) == Some("easeOut"))
                .and_then(|curve| curve.get("duration").and_then(Value::as_double)),
            _ => None,
        };
        let seconds = seconds.ok_or_else(|| later(curve.place, "Children that move along this curve"))?;
        if self.is_in_body {
            return Err(later(set.place, ".contentAnimation in a component with a state"));
        }
        if self.within > 0 || !self.branches.is_empty() {
            return Err(later(set.place, ".contentAnimation on a view inside the page"));
        }
        if self.structural.is_some_and(|known| known != seconds) {
            return Err(later(set.place, "A second .contentAnimation"));
        }
        self.structural = Some(seconds);
        Ok(())
    }

    fn transition(&mut self, set: &Set<'a>, props: &mut Vec<Prop>) -> Result<()> {
        let timing = match set.get("curve") {
            Some((Written::Expr(curve), scope)) => {
                let known = match self.constant(curve, scope)? {
                    Some(ref known @ Value::Record(ref curve)) if delay(known).is_none() => curve
                        .get("curve")
                        .and_then(Value::as_str)
                        .zip(curve.get("duration").and_then(Value::as_double))
                        .map(|(name, seconds)| format!("/{seconds}/{name}")),
                    _ => None,
                };
                known.ok_or_else(|| later(curve.place, "A transition with this curve"))?
            }
            _ => String::new(),
        };
        let Some((Written::Expr(comes), scope)) = set.get("in") else {
            return Err(later(set.place, "This transition"));
        };
        let mut code = self.moves(comes, scope, true, &timing)?;
        let goes = match set.get("out") {
            Some((Written::Expr(goes), scope)) => Some(self.moves(goes, scope, false, &timing)?),
            _ if self.only_fades(comes, scope)? => None,
            _ => Some(self.moves(comes, scope, false, &timing)?),
        };
        if let Some(goes) = goes {
            code.push(Instr::Push(Value::string("|")));
            append(&mut code, goes);
            code.push(Instr::Concat(3));
        }
        props.push(Prop::new(PropKey::Transition, self.settled(code)));
        Ok(())
    }

    fn only_fades(&mut self, e: &'a Expr, scope: &Scope<'a>) -> Result<bool> {
        let (e, scope) = self.resolved(e, scope);
        if let ExprKind::Choose { then, otherwise, .. } = &e.kind {
            return Ok(self.only_fades(then, &scope)? && self.only_fades(otherwise, &scope)?);
        }
        let mut moves = Moves::default();
        self.add_moves(e, &scope, &mut moves)?;
        Ok(moves.is_only_fade())
    }

    fn moves(&mut self, e: &'a Expr, scope: &Scope<'a>, comes: bool, timing: &str) -> Result<Vec<Instr>> {
        let (e, scope) = self.resolved(e, scope);
        if let ExprKind::Choose { condition, then, otherwise } = &e.kind {
            let mut code = self.code(condition, &scope)?;
            let then = self.moves(then, &scope, comes, timing)?;
            let otherwise = self.moves(otherwise, &scope, comes, timing)?;
            let put = |part: Vec<Instr>| {
                |_: &mut Self, code: &mut Vec<Instr>| {
                    append(code, part);
                    Ok(())
                }
            };
            self.choose(0, &mut code, put(then), put(otherwise))?;
            return Ok(code);
        }
        let mut moves = Moves::default();
        self.add_moves(e, &scope, &mut moves)?;
        let name = moves.name(comes).ok_or_else(|| later(e.place, "A scale and a slide together"))?;
        let timing = if name == "none" { "" } else { timing };
        Ok(push(Value::string(&format!("{name}{timing}"))))
    }

    fn add_moves(&mut self, e: &'a Expr, scope: &Scope<'a>, moves: &mut Moves) -> Result<()> {
        let (e, scope) = self.resolved(e, scope);
        match &e.kind {
            ExprKind::Binary(BinaryOp::Add, a, b) => {
                self.add_moves(a, &scope, moves)?;
                self.add_moves(b, &scope, moves)
            }
            ExprKind::Make { choice: Some(choice), given: written } => {
                let mut amount = |name: &str| match given(written, name) {
                    Some(value) => match self.constant(value, &scope)?.as_ref().and_then(Value::as_double) {
                        Some(amount) => Ok(Some(amount)),
                        None => Err(later(value.place, "A transition with an amount that is worked out")),
                    },
                    None => Ok(None),
                };
                match *choice {
                    "fade" => moves.fades = true,
                    "scale" => moves.scale = Some(amount("from")?.unwrap_or(SCALED)),
                    "slide" => {
                        let by = amount("by")?;
                        let edge = match given(written, "edge") {
                            Some(edge) => self.constant(edge, &scope)?,
                            None => None,
                        };
                        let side = match edge.as_ref().and_then(Value::as_str) {
                            Some("top") => "slideTop",
                            Some("bottom") => "slideBottom",
                            Some("leading") => "slideLeft",
                            Some("trailing") => "slideRight",
                            _ => return Err(later(e.place, "A slide from an edge that is worked out")),
                        };
                        moves.slide = Some((side, by));
                    }
                    _ => {}
                }
                Ok(())
            }
            _ => Err(later(e.place, "A transition that is worked out")),
        }
    }
}

fn is_long_dash(dash: &Value) -> bool {
    dash.as_list().is_some_and(|numbers| numbers.len() > 2)
}
