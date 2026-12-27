use loom_compiler::next::place::Place;
use loom_page::PropKey;

use crate::old::tree::{Argument, Expr, ExprKind, Modifier, Statement, Value, View};

#[derive(Clone, Debug)]
pub enum Given<'e> {
    One(&'e Expr),
    Fields(Vec<(&'e str, &'e Expr)>),
    Color { color: Option<&'e Expr>, light: Option<&'e Expr>, dark: Option<&'e Expr>, opacity: Option<&'e Expr> },
    Word(&'static str),
    Number(f64),
    Yes,
    Block { body: &'e [Statement], place: Place, is_exclusive: bool },
}

#[derive(Clone, Debug)]
pub struct Prop<'e> {
    pub key: PropKey,
    pub given: Given<'e>,
    pub place: Place,
}

#[derive(Clone, Debug)]
pub enum Part<'e> {
    Prop(Prop<'e>),
    Geometry(&'e Expr, Place),
    Views(&'e Modifier, &'e [View]),
    Unknown(&'e Modifier),
}

const COLORS: &[&str] = &[
    "color",
    "foreground",
    "background",
    "fill",
    "tint",
    "pressColor",
    "hoverColor",
    "hoverTint",
    "pressTint",
    "borderColor",
    "border",
    "hoverBorder",
    "pressBorder",
];

pub fn side(label: &str) -> Option<&'static str> {
    Some(match label {
        "top" => "top",
        "bottom" => "bottom",
        "leading" | "left" => "leading",
        "trailing" | "right" => "trailing",
        _ => return None,
    })
}

fn room(name: &str, label: &str) -> Option<PropKey> {
    use PropKey::*;
    let keys = match name {
        "padding" => [Padding, PaddingH, PaddingV, PaddingTop, PaddingBottom, PaddingLeading, PaddingTrailing],
        _ => [Margin, MarginH, MarginV, MarginTop, MarginBottom, MarginLeading, MarginTrailing],
    };
    let at = match label {
        "all" => 0,
        "h" | "horizontal" => 1,
        "v" | "vertical" => 2,
        "top" => 3,
        "bottom" => 4,
        "leading" | "left" => 5,
        "trailing" | "right" => 6,
        _ => return None,
    };
    Some(keys[at])
}

fn record_key(name: &str, has_labels: bool) -> Option<PropKey> {
    use PropKey::*;
    Some(match name {
        "contentInsets" => ContentInsets,
        "scrollerInsets" => ScrollerInsets,
        "loadMore" => LoadMore,
        _ if !has_labels => return None,
        "gradient" => Gradient,
        "shadow" => ShadowStyle,
        "transform" => Transform,
        "anchor" => Anchor,
        "stroke" => Stroke,
        "cornerRadius" | "radius" | "corner" => Corners,
        "animation" => Animation,
        "keyframes" => Keyframes,
        "colorAnimation" => ColorAnimation,
        _ => return None,
    })
}

pub fn label_key(name: &str, label: &str) -> Option<PropKey> {
    use PropKey::*;
    match (name, label) {
        ("padding" | "margin", _) => room(name, label),
        ("lineHeight", "points") => Some(LineHeightPoints),
        ("lineHeight", "multiple") => Some(LineHeight),
        ("offset", "x") => Some(OffsetX),
        ("offset", "y") => Some(OffsetY),
        ("scale", "x") => Some(ScaleX),
        ("scale", "y") => Some(ScaleY),
        ("border", "width") => Some(BorderWidth),
        ("border", "color") => Some(BorderColor),
        ("border", "dash") => Some(Dash),
        ("border", "background") => Some(BorderBackground),
        ("accessibility", "label") => Some(AccessibilityLabel),
        ("accessibility", "role") => Some(AccessibilityRole),
        ("accessibility", "value") => Some(AccessibilityValue),
        ("accessibility", "help") => Some(AccessibilityHelp),
        ("accessibility", "selected") => Some(AccessibilitySelected),
        ("lineHeight" | "offset" | "scale" | "border" | "accessibility", _) => None,
        _ => PropKey::named(label),
    }
}

pub fn first_key(name: &str) -> Option<PropKey> {
    match name {
        "border" => Some(PropKey::BorderColor),
        "frame" => Some(PropKey::Width),
        "accessibility" => Some(PropKey::AccessibilityLabel),
        name => PropKey::named(name),
    }
}

pub fn event_key(name: &str) -> Option<PropKey> {
    match name {
        "action" => Some(PropKey::OnTap),
        "reveal" | "onSwipeDrag" => Some(PropKey::OnReveal),
        "accessibilityAction" => Some(PropKey::OnAccessibilityAction),
        name if name.starts_with("on") => PropKey::named(name),
        _ => None,
    }
}

pub fn is_exclusive(arguments: &[Argument]) -> bool {
    arguments.iter().any(|a| a.is("exclusive") && a.expr().is_some_and(|e| matches!(e.kind, ExprKind::Bool(true))))
}

pub fn parts<'e>(modifier: &'e Modifier, is_known: impl Fn(&str) -> bool) -> Vec<Part<'e>> {
    let name = modifier.name.text.as_str();
    let place = modifier.place;
    if let Some(views) = &modifier.views {
        return vec![Part::Views(modifier, views)];
    }
    let prop = |key: PropKey, given: Given<'e>| Part::Prop(Prop { key, given, place });
    let arguments = &modifier.arguments;
    match name {
        "geometry" => {
            return arguments.first().and_then(Argument::expr).map(|e| Part::Geometry(e, place)).into_iter().collect();
        }
        "bold" => return vec![prop(PropKey::FontWeight, Given::Word("bold"))],
        "onSwipeDrag" => return vec![Part::Unknown(modifier)],
        _ => {}
    }
    let mut out = Vec::new();
    let has_block = arguments.iter().any(|a| matches!(a.value, Value::Actions(..)));
    let exclusive = has_block && is_exclusive(arguments);
    for argument in arguments {
        if let Value::Actions(body, block) = &argument.value {
            match event_key(name) {
                Some(key) => {
                    out.push(prop(key, Given::Block { body, place: *block, is_exclusive: exclusive }));
                }
                None => return vec![Part::Unknown(modifier)],
            }
        }
    }
    let given: Vec<(Option<&'e str>, &'e Expr)> = arguments
        .iter()
        .filter(|a| !(has_block && a.is("exclusive")))
        .filter_map(|a| Some((a.label.as_ref().map(|l| l.text.as_str()), a.expr()?)))
        .collect();
    let is_tint = |label: Option<&str>| matches!(label, Some("opacity" | "alpha" | "light" | "dark"));
    let mut rest = given.clone();
    if COLORS.contains(&name) && given.iter().any(|(label, _)| is_tint(*label)) {
        let find = |names: &[&str]| given.iter().find(|(l, _)| l.is_some_and(|l| names.contains(&l))).map(|(_, e)| *e);
        let first = given.first().filter(|(label, _)| label.is_none()).map(|(_, e)| *e);
        let key = if name == "border" { Some(PropKey::BorderColor) } else { PropKey::named(name) };
        let Some(key) = key else { return vec![Part::Unknown(modifier)] };
        let color = find(&["color"]).or(first);
        let (light, dark, opacity) = (find(&["light"]), find(&["dark"]), find(&["opacity", "alpha"]));
        out.push(prop(key, Given::Color { color, light, dark, opacity }));
        rest.retain(|(label, _)| label.is_some_and(|l| l != "color") && !is_tint(*label));
        if rest.is_empty() {
            return out;
        }
    }
    if name == "reveal" {
        let fields: Vec<_> = rest.iter().filter_map(|(label, e)| Some(((*label)?, *e))).collect();
        if !fields.is_empty() {
            out.push(prop(PropKey::Reveal, Given::Fields(fields)));
        }
        return out;
    }
    if let Some(key) = record_key(name, rest.iter().any(|(label, _)| label.is_some())) {
        let plain = if key == PropKey::Corners { "all" } else { "value" };
        let fields = rest.iter().map(|(label, e)| (label.unwrap_or(plain), *e)).collect();
        out.push(prop(key, Given::Fields(fields)));
        return out;
    }
    if name == "border" && rest.iter().any(|(label, _)| label.and_then(side).is_some()) {
        let sides = rest.iter().filter_map(|(label, e)| Some((side((*label)?)?, *e))).collect();
        out.push(prop(PropKey::BorderSides, Given::Fields(sides)));
        rest.retain(|(label, _)| label.and_then(side).is_none());
        let has_color = rest.iter().any(|(label, _)| label.is_none_or(|l| l == "color"));
        let is_colored = out.iter().any(|part| matches!(part, Part::Prop(p) if p.key == PropKey::BorderColor));
        if !has_color && !is_colored {
            out.push(prop(PropKey::BorderColor, Given::Word("separator")));
        }
        if rest.is_empty() {
            return out;
        }
    }
    for (at, (label, e)) in rest.iter().enumerate() {
        let key = match label {
            Some(label) => label_key(name, label),
            None if at == 0 => first_key(name),
            None if name == "border" => Some(PropKey::BorderWidth),
            None => None,
        };
        match key {
            Some(key) if is_known(name) => out.push(prop(key, Given::One(e))),
            _ => return vec![Part::Unknown(modifier)],
        }
    }
    if arguments.is_empty() {
        match name {
            "border" => {
                out.push(prop(PropKey::BorderWidth, Given::Number(1.0)));
                out.push(prop(PropKey::BorderColor, Given::Word("separator")));
            }
            "grow" | "fill" | "flexible" => out.push(prop(PropKey::Grow, Given::Number(1.0))),
            "fillWidth" => out.push(prop(PropKey::MaxWidth, Given::Word("infinity"))),
            "fillHeight" => out.push(prop(PropKey::MaxHeight, Given::Word("infinity"))),
            "shadow" => out.push(prop(PropKey::Shadow, Given::Number(6.0))),
            "animation" => out.push(prop(PropKey::Animation, Given::Number(0.25))),
            "colorAnimation" => out.push(prop(PropKey::ColorAnimation, Given::Number(0.25))),
            name => match PropKey::named(name) {
                Some(key) if is_known(name) => out.push(prop(key, Given::Yes)),
                _ => return vec![Part::Unknown(modifier)],
            },
        }
    }
    out
}

#[derive(Default)]
pub struct Props<'e> {
    pub all: Vec<Prop<'e>>,
    pub geometry: Option<(&'e Expr, Place)>,
    pub unknown: Vec<&'e Modifier>,
    pub over: Vec<&'e Modifier>,
    pub is_titled: bool,
}

impl<'e> Props<'e> {
    pub fn add(&mut self, part: Part<'e>) {
        match part {
            Part::Prop(prop) => self.put(prop),
            Part::Geometry(e, place) => self.geometry = Some((e, place)),
            Part::Views(modifier, _) => self.over.push(modifier),
            Part::Unknown(modifier) => self.unknown.push(modifier),
        }
    }

    pub fn put(&mut self, prop: Prop<'e>) {
        self.all.retain(|known| known.key != prop.key);
        self.all.push(prop);
    }

    pub fn has(&self, key: PropKey) -> bool {
        self.all.iter().any(|prop| prop.key == key)
    }

    pub fn find(&self, key: PropKey) -> Option<&Prop<'e>> {
        self.all.iter().find(|prop| prop.key == key)
    }

    pub fn take_if(&mut self, key: PropKey, is_it: impl Fn(&Prop) -> bool) -> Option<Prop<'e>> {
        let at = self.all.iter().position(|prop| prop.key == key && is_it(prop))?;
        Some(self.all.remove(at))
    }

    pub fn take(&mut self, key: PropKey) -> Option<Prop<'e>> {
        let at = self.all.iter().position(|prop| prop.key == key)?;
        Some(self.all.remove(at))
    }
}
