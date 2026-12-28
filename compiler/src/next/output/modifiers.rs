use std::sync::LazyLock;

use loom_page::{Instr, Node, NodeKind, Prop, PropKey, PropValue, Value};

use super::checked::{Action, AppName, Block, Expr, ExprKind, ExternId, Given, Modifier, Type, Value as Written};
use super::events::Changes;
use super::scope::Scope;
use super::views::Layer;
use super::{MOST_PROPERTIES, Result, Writer, later, too_long};
use crate::next::mistake::Mistake;
use crate::next::place::Place;
use crate::next::table::{self, Argument, Preset, Property, Repeats, TITLED_BUTTON, repeats};

pub(super) struct Set<'a> {
    pub name: &'a str,
    pub given: Vec<(&'static str, &'a Written, Scope<'a>)>,
    does: Option<(&'a Action, Scope<'a>)>,
    block: Option<&'a Block>,
    from: Scope<'a>,
    pub place: Place,
}

impl<'a> Set<'a> {
    fn of(modifier: &'a Modifier, scope: &Scope<'a>) -> Option<Set<'a>> {
        let (name, given, does, block, place) = match modifier {
            Modifier::BuiltIn { name, given, block, place } => (*name, given, None, block.as_ref(), *place),
            Modifier::On { name, given, action, place } => (*name, given, Some(action), None, *place),
            Modifier::Extern { .. } | Modifier::Environment { .. } => return None,
        };
        let given = given.iter().map(|given| (given.name, &given.value, scope.clone())).collect();
        Some(Set { name, given, does: does.map(|does| (does, scope.clone())), block, from: scope.clone(), place })
    }

    fn sets(&self) -> Vec<table::Set<'_>> {
        let names: Vec<&str> = self.given.iter().map(|given| given.0).collect();
        table::sets(self.name, &names)
    }

    pub fn get(&self, name: &str) -> Option<(&'a Written, &Scope<'a>)> {
        self.given.iter().find(|given| given.0 == name).map(|(_, value, scope)| (*value, scope))
    }

    pub fn last_of(&self, names: &[&str]) -> Place {
        let last = self.given.iter().rev().find(|(name, ..)| names.contains(name));
        match last {
            Some((_, Written::Expr(value), _)) => value.place,
            _ => self.place,
        }
    }

    fn is_still_seen(&mut self, over: &[Property]) -> bool {
        let set = self.sets();
        let is_over = |set: &table::Set| over.contains(&set.property);
        let is_whole = set.iter().any(|set| set.by.is_none() && !is_over(set));
        let mut keeps = vec![is_whole; self.given.len()];
        for set in &set {
            if let Some(by) = set.by
                && !is_over(set)
            {
                keeps[by] = true;
            }
        }
        let is_seen = is_whole || keeps.contains(&true);
        let mut keeps = keeps.into_iter();
        self.given.retain(|_| keeps.next().unwrap_or(true));
        is_seen
    }
}

pub(super) fn laid<'a>(layers: &[Layer<'a>], scope: &Scope<'a>) -> Result<Vec<Set<'a>>> {
    let mut list = Vec::new();
    for layer in layers {
        let from = layer.scope.at(scope.count);
        for set in layer.modifiers.iter().filter_map(|modifier| Set::of(modifier, &from)) {
            says_something(&set)?;
            lay(&mut list, set);
        }
    }
    Ok(list)
}

fn extern_of(modifier: &Modifier) -> Option<ExternId> {
    match modifier {
        Modifier::Extern { modifier, .. } => Some(*modifier),
        _ => None,
    }
}

fn lay<'a>(list: &mut Vec<Set<'a>>, new: Set<'a>) {
    match repeats(new.name) {
        Repeats::Always => {
            let first = list.iter().position(|set| set.name == new.name).unwrap_or(list.len());
            return list.insert(first, new);
        }
        Repeats::With(by) => {
            let is_same = |set: &Set| set.name == new.name && set.get(by).map(|g| g.0) == new.get(by).map(|g| g.0);
            list.retain(|set| !is_same(set));
            return list.push(new);
        }
        Repeats::Never => {}
    }
    let over: Vec<Property> = new.sets().iter().map(|set| set.property).collect();
    list.retain_mut(|set| set.is_still_seen(&over));
    let plain = |set: &Set| set.does.is_none() && set.block.is_none();
    match list.iter_mut().find(|set| set.name == new.name && plain(set) && plain(&new)) {
        Some(same) => {
            same.given.retain(|(name, ..)| new.get(name).is_none());
            same.given.extend(new.given);
        }
        None => list.push(new),
    }
}

static TITLED: LazyLock<Vec<Modifier>> = LazyLock::new(|| {
    let mut modifiers: Vec<Modifier> = Vec::new();
    for preset in presets("Button").filter(|preset| preset.argument != "disabled") {
        let Some(entry) = table::modifier(preset.modifier) else { continue };
        let form = &entry.forms[0];
        let argument = form.argument(preset.argument).unwrap_or(&form.arguments[0]);
        let new = Given { name: preset.argument, value: Written::Expr(preset_value(argument, preset.value)) };
        match modifiers.last_mut() {
            Some(Modifier::BuiltIn { name, given, .. }) if *name == preset.modifier => given.push(new),
            _ => modifiers.push(Modifier::BuiltIn {
                name: preset.modifier,
                given: vec![new],
                block: None,
                place: Place::default(),
            }),
        }
    }
    modifiers
});

fn presets(of: &str) -> impl Iterator<Item = &'static Preset> {
    TITLED_BUTTON.iter().filter(move |preset| preset.of == of)
}

fn preset_number(of: &str, modifier: &str, argument: &str) -> f64 {
    let is_it = |preset: &&Preset| preset.modifier == modifier && preset.argument == argument;
    presets(of).find(is_it).and_then(|preset| preset.value.parse().ok()).unwrap_or(1.0)
}

fn preset_value(argument: &Argument, value: &'static str) -> Expr {
    let expr = |ty: Type, kind: ExprKind| Expr { kind, ty, place: Place::default() };
    let Some(name) = value.strip_prefix('.') else {
        return expr(Type::Number, ExprKind::Number(value.parse().unwrap_or_default()));
    };
    let shape = argument.accepts().into_iter().find_map(|ty| match ty {
        Type::BuiltIn(of) => table::shape(of).and_then(|shape| shape.choice(name)).map(|choice| (of, choice.name)),
        _ => None,
    });
    match shape {
        Some((of, name)) => expr(Type::BuiltIn(of), ExprKind::Make { choice: Some(name), given: Vec::new() }),
        None => expr(Type::Color, ExprKind::App { kind: AppName::Color, name: name.into() }),
    }
}

const PLAIN: &[(&str, &str, PropKey)] = &[
    ("align", "place", PropKey::Align),
    ("justify", "place", PropKey::Justify),
    ("anchor", "place", PropKey::Anchor),
    ("transform", "matrix", PropKey::Transform),
    ("fit", "how", PropKey::ContentMode),
    ("font", "design", PropKey::FontDesign),
    ("font", "digits", PropKey::Monospaced),
    ("textTransition", "kind", PropKey::ContentTransition),
    ("matchedGeometry", "name", PropKey::MatchedGeometry),
    ("frame", "width", PropKey::Width),
    ("frame", "height", PropKey::Height),
    ("frame", "minWidth", PropKey::MinWidth),
    ("frame", "maxWidth", PropKey::MaxWidth),
    ("frame", "minHeight", PropKey::MinHeight),
    ("frame", "maxHeight", PropKey::MaxHeight),
    ("priority", "n", PropKey::Priority),
    ("aspect", "ratio", PropKey::Aspect),
    ("padding", "all", PropKey::Padding),
    ("padding", "h", PropKey::PaddingH),
    ("padding", "v", PropKey::PaddingV),
    ("padding", "top", PropKey::PaddingTop),
    ("padding", "bottom", PropKey::PaddingBottom),
    ("padding", "leading", PropKey::PaddingLeading),
    ("padding", "trailing", PropKey::PaddingTrailing),
    ("margin", "all", PropKey::Margin),
    ("margin", "h", PropKey::MarginH),
    ("margin", "v", PropKey::MarginV),
    ("margin", "top", PropKey::MarginTop),
    ("margin", "bottom", PropKey::MarginBottom),
    ("margin", "leading", PropKey::MarginLeading),
    ("margin", "trailing", PropKey::MarginTrailing),
    ("alignSelf", "place", PropKey::AlignSelf),
    ("offset", "x", PropKey::OffsetX),
    ("offset", "y", PropKey::OffsetY),
    ("rotation", "degrees", PropKey::Rotation),
    ("scale", "s", PropKey::Scale),
    ("scale", "x", PropKey::ScaleX),
    ("scale", "y", PropKey::ScaleY),
    ("scale", "press", PropKey::PressScale),
    ("id", "name", PropKey::Id),
    ("font", "name", PropKey::Font),
    ("font", "size", PropKey::FontSize),
    ("font", "weight", PropKey::FontWeight),
    ("font", "italic", PropKey::Italic),
    ("lineLimit", "n", PropKey::LineLimit),
    ("truncation", "where", PropKey::Truncation),
    ("textAlign", "align", PropKey::TextAlign),
    ("opacity", "n", PropKey::Opacity),
    ("opacity", "press", PropKey::PressOpacity),
    ("tint", "color", PropKey::Tint),
    ("direction", "direction", PropKey::LayoutDirection),
    ("cursor", "shape", PropKey::Cursor),
    ("tooltip", "text", PropKey::Tooltip),
    ("limit", "n", PropKey::Limit),
    ("accessibility", "label", PropKey::AccessibilityLabel),
    ("accessibility", "role", PropKey::AccessibilityRole),
    ("accessibility", "value", PropKey::AccessibilityValue),
    ("accessibility", "hint", PropKey::AccessibilityHelp),
    ("accessibility", "selected", PropKey::AccessibilitySelected),
];

const NOTHING: [(&str, &str); 7] = [
    ("padding", "0"),
    ("margin", "0"),
    ("offset", "x: 0"),
    ("cornerRadius", "0"),
    ("contentInsets", "top: 0"),
    ("scrollBar", ".automatic"),
    ("reveal", "trailing: [RevealAction(…)]"),
];

const MADE_LATER: usize = 4;

const SAYS_ITSELF: [(NodeKind, &str, &str); 3] = [
    (NodeKind::Toggle, "Toggle", "on"),
    (NodeKind::CheckBox, "CheckBox", "checked"),
    (NodeKind::RadioButton, "RadioButton", "chosen"),
];

const HOLDS_A_VALUE: [NodeKind; 7] = [
    NodeKind::Slider,
    NodeKind::Segments,
    NodeKind::ComboBox,
    NodeKind::Progress,
    NodeKind::Spinner,
    NodeKind::TextField,
    NodeKind::Media,
];

const REPEATED: [PropKey; 3] = [PropKey::AppModifier, PropKey::TapPoint, PropKey::HoverPoint];

const SAME: [(&str, &str); 2] = [("fill", "background"), ("stroke", "border")];

const DEFAULT: &[(&str, &str, PropKey, f64)] = &[("grow", "share", PropKey::Grow, 1.0)];

const FLAGS: &[(&str, &str, PropKey, &str)] = &[
    ("fillWidth", "", PropKey::MaxWidth, "infinity"),
    ("fillHeight", "", PropKey::MaxHeight, "infinity"),
    ("bold", "", PropKey::FontWeight, "bold"),
    ("italic", "", PropKey::Italic, ""),
    ("underline", "", PropKey::Underline, ""),
    ("strikethrough", "", PropKey::Strikethrough, ""),
    ("compact", "condition", PropKey::Compact, ""),
    ("mirrored", "", PropKey::FlipsForRightToLeft, ""),
    ("hidden", "condition", PropKey::Hidden, ""),
    ("disabled", "condition", PropKey::Disabled, ""),
    ("clip", "", PropKey::Clip, ""),
    ("secure", "", PropKey::Secure, ""),
    ("focusable", "condition", PropKey::TakesFocus, ""),
    ("elastic", "condition", PropKey::Elastic, ""),
    ("revealsSpoilers", "condition", PropKey::RevealsSpoilers, ""),
];

fn says_something(set: &Set) -> Result<()> {
    let is_empty = set.given.is_empty() && set.does.is_none() && set.block.is_none();
    let is_flag = FLAGS.iter().any(|(name, ..)| *name == set.name);
    let instead = NOTHING.iter().find(|(name, _)| *name == set.name);
    let needs_a_value = instead.is_some() || PLAIN.iter().any(|(name, ..)| *name == set.name);
    if !is_empty || is_flag || !needs_a_value {
        return Ok(());
    }
    let help = match instead {
        Some((name, value)) => format!("Write `.{name}({value})`, or leave it out"),
        None => "Leave it out if it has none".into(),
    };
    Err(Box::new(Mistake::error(set.place, format!("`.{}()` needs a value", set.name)).help(help)))
}

fn not_yet(set: &Set) -> Box<Mistake> {
    let arguments = PLAIN.iter().map(|&(name, argument, _)| (name, argument));
    let arguments = arguments.chain(DEFAULT.iter().map(|&(name, argument, ..)| (name, argument)));
    let known: Vec<_> = arguments.filter(|(name, _)| *name == set.name).map(|(_, argument)| argument).collect();
    let missing = set.given.iter().find(|(argument, ..)| !known.contains(argument));
    match missing.filter(|_| !known.is_empty()) {
        Some((argument, Written::Expr(value), _)) => later(value.place, &format!(".{}({argument}:)", set.name)),
        _ => later(set.place, &format!(".{}", set.name)),
    }
}

impl<'a> Writer<'a> {
    pub(super) fn title(&mut self, title: PropValue) -> i32 {
        let lines = preset_number("Text", "lineLimit", "n") as i64;
        let limit = Prop::new(PropKey::LineLimit, PropValue::Constant(Value::Int(lines)));
        self.add(Node::new(NodeKind::Text, vec![Prop::new(PropKey::Text, title), limit], Vec::new()))
    }

    pub(super) fn titled(&mut self, own: &Layer<'a>, layers: &[Layer<'a>], props: &mut Vec<Prop>) -> Result<()> {
        let titled = Layer { modifiers: &TITLED, scope: Scope::empty().at(own.scope.count) };
        self.modifiers(NodeKind::Button, &[titled, own.clone()], &own.scope, layers, None, props)?;
        let has = |key: PropKey| props.iter().find(|prop| prop.key == key);
        if let (Some(disabled), None) = (has(PropKey::Disabled), has(PropKey::Opacity)) {
            let faded = |is: bool| Value::Double(if is { preset_number("Button", "opacity", "disabled") } else { 1.0 });
            let opacity = match &disabled.value {
                PropValue::Constant(is) => PropValue::Constant(faded(is.is_truthy())),
                PropValue::Expr(is) => {
                    let mut code = self.code_of(*is);
                    let push = |value: Value| {
                        move |_: &mut Self, code: &mut Vec<Instr>| {
                            code.push(Instr::Push(value));
                            Ok(())
                        }
                    };
                    self.choose(0, &mut code, push(faded(true)), push(Value::Int(1)))?;
                    self.settled(code)
                }
                _ => return Ok(()),
            };
            props.push(Prop::new(PropKey::Opacity, opacity));
        }
        Ok(())
    }

    pub(super) fn modifiers(
        &mut self,
        kind: NodeKind,
        own: &[Layer<'a>],
        scope: &Scope<'a>,
        layers: &[Layer<'a>],
        changes: Option<&Changes<'a>>,
        props: &mut Vec<Prop>,
    ) -> Result<()> {
        let mut list: Vec<Set<'a>> = Vec::new();
        let mut painted: Vec<(ExternId, &'a Modifier, Scope<'a>)> = Vec::new();
        for layer in own.iter().chain(layers) {
            let from = layer.scope.at(scope.count);
            let is_set = |id: ExternId| layer.modifiers.iter().any(|one| extern_of(one) == Some(id));
            painted.retain(|(id, ..)| !is_set(*id));
            for modifier in layer.modifiers {
                match Set::of(modifier, &from) {
                    Some(set) => {
                        says_something(&set)?;
                        lay(&mut list, set);
                    }
                    None => painted.extend(extern_of(modifier).map(|id| (id, modifier, from.clone()))),
                }
            }
        }
        if changes.is_some_and(|changes| changes.label.is_some()) {
            self.fits_a_label(&list)?;
        }
        let given = props.len();
        for (_, modifier, from) in &painted {
            props.push(self.app_modifier(modifier, from)?);
        }
        let has = |name: &str| list.iter().find(|set| set.name == name);
        let is_switch = matches!(kind, NodeKind::Toggle | NodeKind::CheckBox | NodeKind::RadioButton);
        if let (true, Some(set), Some(_)) = (is_switch, has("onTap"), has("onChange")) {
            return Err(later(set.place, ".onTap beside .onChange"));
        }
        for (one, other) in SAME {
            if let (Some(_), Some(set)) = (has(one), has(other)) {
                return Err(later(set.place, &format!(".{other} beside .{one}")));
            }
        }
        if let (Some(set), Some(_)) = (has("background"), props.iter().find(|prop| prop.key == PropKey::PathData)) {
            return Err(later(set.place, ".background behind a Path"));
        }
        let is_high = has("fillHeight").is_some()
            || has("frame").is_some_and(|set| set.get("height").or(set.get("minHeight")).is_some());
        let writes = changes.filter(|changes| is_switch && changes.into.is_some());
        let mut is_heard = false;
        let mut ends: Vec<(usize, &Set<'a>)> = Vec::with_capacity(list.len());
        let (keys, others): (Vec<_>, Vec<_>) = list.iter().partition(|set| set.name == "onKey");
        for set in others.into_iter().chain(keys) {
            match (&set.does, writes) {
                (Some((action, from)), Some(changes)) if set.name == "onTap" => {
                    self.tapped(set, action, from.clone(), changes, props)?;
                    is_heard = true;
                }
                (Some((action, from)), _) => {
                    let from = if is_switch && set.name == "onTap" { from.afresh() } else { from.clone() };
                    self.event(kind, set, action, from, changes, props)?;
                }
                (None, _) if kind == NodeKind::Text && set.name == "align" => self.text_place(set, is_high, props)?,
                (None, _) => self.modifier(kind, set, props)?,
            }
            ends.push((props.len(), set));
        }
        if !is_heard && has("onChange").is_none() {
            self.changed(None, scope.count, changes, props)?;
        }
        for (at, prop) in props.iter().enumerate().skip(given).filter(|(_, prop)| !REPEATED.contains(&prop.key)) {
            let Some(other) = props[given..at].iter().position(|other| other.key == prop.key) else { continue };
            let by = |at: usize| ends.iter().find(|(end, _)| at < *end).map(|(_, set)| *set);
            return Err(match (by(given + other), by(at)) {
                (Some(one), Some(two)) => later(two.place, &format!(".{} beside .{}", two.name, one.name)),
                _ => later(self.at, "Two modifiers that set the same"),
            });
        }
        if props.len() + MADE_LATER > MOST_PROPERTIES {
            return Err(too_long(list.last().map_or(self.at, |set| set.place)));
        }
        Ok(())
    }

    fn fits_a_label(&self, list: &[Set<'a>]) -> Result<()> {
        for set in list {
            let what = match set.name {
                "align" => ".align",
                "accessibility" if set.get("role").is_some() => ".accessibility(role:)",
                "accessibility" if set.get("value").is_some() => ".accessibility(value:)",
                _ => continue,
            };
            return Err(later(set.place, &format!("{what} on a control with a label")));
        }
        Ok(())
    }

    fn text_place(&mut self, set: &Set<'a>, is_high: bool, props: &mut Vec<Prop>) -> Result<()> {
        let Some((Written::Expr(place), scope)) = set.get("place") else { return Err(later(set.place, ".align")) };
        let place = self.constant(place, scope)?;
        let place = place.as_ref().and_then(Value::as_str).unwrap_or_default();
        let side = match place {
            "topLeading" | "leading" | "bottomLeading" => "leading",
            "top" | "center" | "bottom" => "center",
            "topTrailing" | "trailing" | "bottomTrailing" => "trailing",
            _ => return Err(later(set.place, "This place of a text in its frame")),
        };
        if is_high && !place.starts_with("top") {
            return Err(later(set.place, "A text in the middle of a higher frame"));
        }
        props.push(Prop::new(PropKey::TextAlign, PropValue::Constant(Value::string(side))));
        Ok(())
    }

    fn app_modifier(&mut self, modifier: &'a Modifier, scope: &Scope<'a>) -> Result<Prop> {
        let Modifier::Extern { modifier, given, place } = modifier else {
            return Err(later(self.at, "This modifier"));
        };
        let mut code = vec![Instr::Push(Value::string(&self.page.external(*modifier).name))];
        let count = self.given_to_app(*modifier, given, scope, &mut code)?;
        if code.len() > super::expressions::LONGEST_CODE {
            return Err(super::too_long(*place));
        }
        code.push(Instr::MakeList(u16::from(count) + 1));
        Ok(Prop::new(PropKey::AppModifier, self.settled(code)))
    }

    fn modifier(&mut self, kind: NodeKind, set: &Set<'a>, props: &mut Vec<Prop>) -> Result<()> {
        if set.block.is_some() {
            return Err(later(set.place, &format!(".{}", set.name)));
        }
        if set.name == "contentInsets" && matches!(kind, NodeKind::Hscroll | NodeKind::Hlist) {
            return Err(later(set.place, ".contentInsets on what scrolls sideways"));
        }
        let is_scroll_s = matches!(set.name, "contentInsets" | "scrollBar" | "elastic");
        if is_scroll_s
            && matches!(kind, NodeKind::List | NodeKind::Hlist)
            && let Some(around) = &self.scroll_around
        {
            return Err(around.takes(&format!(".{}", set.name), set.place, self.page, &set.from));
        }
        if set.name == "font"
            && set.get("design").is_some()
            && let Some((Written::Expr(digits), scope)) = set.get("digits")
            && self.constant(digits, scope)? != Some(Value::string("digits"))
        {
            return Err(later(set.place, "Digits of their own width in a font with a design"));
        }
        if set.name == "accessibility" && set.get("selected").is_some() {
            if let Some((_, name, is)) = SAYS_ITSELF.iter().find(|(own, ..)| *own == kind) {
                let text = format!("`selected:` can't stand on a `{name}`, which says by itself whether it's {is}");
                return Err(Box::new(Mistake::error(set.last_of(&["selected"]), text).help("Leave it out")));
            }
            if HOLDS_A_VALUE.contains(&kind) && self.may_be_checked(set)? {
                let place = set.last_of(&["role", "selected"]);
                return Err(later(place, "selected: with this role on a view that has a value of its own"));
            }
        }
        if self.look(set, props)? {
            return Ok(());
        }
        let mut known = 0;
        for &(name, argument, key) in PLAIN {
            if name == set.name
                && let Some((value, scope)) = set.get(argument)
            {
                props.push(Prop::new(key, self.modifier_value(key, value, scope, set.place)?));
                known += 1;
            }
        }
        for &(name, argument, key, default) in DEFAULT {
            if name == set.name {
                let value = match set.get(argument) {
                    Some((value, scope)) => {
                        known += 1;
                        self.modifier_value(key, value, scope, set.place)?
                    }
                    None => PropValue::Constant(super::expressions::number(default)),
                };
                props.push(Prop::new(key, value));
            }
        }
        let mut is_flag = false;
        for &(name, argument, key, word) in FLAGS {
            if name == set.name {
                is_flag = true;
                let value = match set.get(argument) {
                    Some((value, scope)) => {
                        known += 1;
                        self.modifier_value(key, value, scope, set.place)?
                    }
                    None if word.is_empty() => PropValue::Constant(Value::Bool(true)),
                    None => PropValue::Constant(Value::string(word)),
                };
                if key == PropKey::TakesFocus {
                    props.push(Prop::new(PropKey::Focusable, value.clone()));
                }
                props.push(Prop::new(key, value));
            }
        }
        if known != set.given.len() || known == 0 && !is_flag && set.name != "grow" {
            return Err(not_yet(set));
        }
        Ok(())
    }

    fn modifier_value(
        &mut self,
        key: PropKey,
        value: &'a Written,
        scope: &Scope<'a>,
        place: Place,
    ) -> Result<PropValue> {
        match value {
            Written::Expr(value) => self.value_of(key, value, scope),
            Written::Binding(_) => Err(later(place, "This binding")),
        }
    }
}
