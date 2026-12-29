use std::rc::Rc;

use super::{
    Align, Border, Content, Context, Control, ControlKind, Field, Fit, Gradient, GradientKind, IS_DISABLED, IS_HOVERED,
    IS_PRESSED, IS_REVEALED, IS_RIGHT_TO_LEFT, KEYS, Kind, LineEnd, LineJoin, Look, PRESS_OPACITY, PathLook, RUN_LINK,
    RUN_SPOILER, RUN_STARTS_LINK, RUN_STRIKETHROUGH, RUN_UNDERLINE, Run, SCROLL_ACROSS, SCROLL_BOUNCES_END,
    SCROLL_BOUNCES_START, SCROLL_HIDES_BAR, SCROLL_PAGES, Scroll, Shadow, Style, Swipe, SwipeAction, Text, Truncation,
    empty, is_visual,
};
use crate::items::Items;
use crate::layout::whole;
use crate::look::{Font, ITALIC, MONOSPACED, Theme, font_size, weight};
use crate::path;
use crate::{Document, Node, NodeKind, Prop, PropKey, PropValue, Record, Value};

const OWN: u16 = 1 << 15;
const BOLD: u32 = 700;

pub(super) struct Props<'a> {
    places: [u16; KEYS],
    app: Vec<u16>,
    props: &'a [Prop],
    own: &'a [Value],
}

impl<'a> Props<'a> {
    pub(super) fn of(document: &'a Document, items: &'a Items, item: u32) -> Props<'a> {
        let mut places = [0; KEYS];
        let mut app = Vec::new();
        let mut k = 0;
        let own = items.values(item);
        let props = &document.nodes[items.node(item) as usize].props[..];
        for (at, p) in props.iter().enumerate().take(usize::from(OWN) - 1) {
            match &p.value {
                PropValue::Constant(_) => places[p.key as usize] = at as u16 + 1,
                PropValue::Expr(_) | PropValue::Binding(_) => {
                    if k < own.len() {
                        places[p.key as usize] = OWN | (k as u16 + 1);
                    }
                    k += 1;
                }
                _ => {}
            }
            if p.key == PropKey::AppModifier && places[p.key as usize] != 0 {
                app.push(places[p.key as usize]);
            }
        }
        Props { places, app, props, own }
    }

    fn app(&self) -> Option<Rc<Vec<Value>>> {
        if self.app.is_empty() {
            return None;
        }
        let app: Vec<_> =
            self.app.iter().filter_map(|&place| self.at(place)).filter(|v| !v.is_null()).cloned().collect();
        (!app.is_empty()).then(|| Rc::new(app))
    }

    pub(super) fn raw(&self, key: PropKey) -> Option<&'a Value> {
        self.at(self.places[key as usize])
    }

    fn at(&self, place: u16) -> Option<&'a Value> {
        if place == 0 {
            None
        } else if place & OWN != 0 {
            self.own.get(usize::from(place & !OWN) - 1)
        } else {
            match &self.props.get(usize::from(place) - 1)?.value {
                PropValue::Constant(c) => Some(c),
                _ => None,
            }
        }
    }

    pub(super) fn get(&self, key: PropKey) -> Option<&'a Value> {
        self.raw(key).filter(|v| !v.is_null())
    }

    fn number(&self, key: PropKey) -> Option<f64> {
        self.get(key).and_then(Value::as_finite_double)
    }

    pub(super) fn text(&self, key: PropKey) -> Option<&'a str> {
        self.get(key).and_then(Value::as_str)
    }

    pub(super) fn truthy(&self, key: PropKey) -> bool {
        self.get(key).is_some_and(Value::is_truthy)
    }

    pub(super) fn string(&self, key: PropKey) -> Rc<str> {
        match self.get(key) {
            Some(Value::String(s)) => s.clone(),
            Some(v) => v.text().into(),
            None => empty(),
        }
    }
}

pub(super) const FONT_KEYS: [PropKey; 8] = [
    PropKey::Font,
    PropKey::FontSize,
    PropKey::FontWeight,
    PropKey::Monospaced,
    PropKey::LineHeight,
    PropKey::LineHeightPoints,
    PropKey::FontDesign,
    PropKey::Italic,
];

#[derive(Default)]
struct Span<'a> {
    text: Option<&'a Value>,
    size: Option<&'a Value>,
    weight: Option<&'a Value>,
    bold: Option<&'a Value>,
    italic: Option<&'a Value>,
    design: Option<&'a Value>,
    mono: Option<&'a Value>,
    rounded: Option<&'a Value>,
    foreground: Option<&'a Value>,
    color: Option<&'a Value>,
    underline: Option<&'a Value>,
    strikethrough: Option<&'a Value>,
    strike: Option<&'a Value>,
    link: Option<&'a Value>,
    spoiler: Option<&'a Value>,
    image: Option<&'a Value>,
}

impl<'a> Span<'a> {
    fn of(record: &'a Record) -> Span<'a> {
        let mut span = Span::default();
        for (name, value) in record.iter() {
            let field = match &**name {
                "text" => &mut span.text,
                "size" => &mut span.size,
                "weight" => &mut span.weight,
                "bold" => &mut span.bold,
                "italic" => &mut span.italic,
                "design" => &mut span.design,
                "mono" => &mut span.mono,
                "rounded" => &mut span.rounded,
                "foreground" => &mut span.foreground,
                "color" => &mut span.color,
                "underline" => &mut span.underline,
                "strikethrough" => &mut span.strikethrough,
                "strike" => &mut span.strike,
                "link" => &mut span.link,
                "spoiler" => &mut span.spoiler,
                "image" => &mut span.image,
                _ => continue,
            };
            *field = Some(value);
        }
        span
    }
}

fn said(value: Option<&Value>) -> Option<&Value> {
    value.filter(|value| value.is_truthy())
}

fn field<'a>(record: &'a Record, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().find_map(|k| record.get(k)).filter(|v| !v.is_null())
}

fn number_of(record: &Record, keys: &[&str]) -> Option<f64> {
    field(record, keys).and_then(Value::as_finite_double)
}

fn pair_of(value: &Value) -> Option<(f64, f64)> {
    match value {
        Value::List(l) if l.len() == 2 => Some((l[0].as_finite_double()?, l[1].as_finite_double()?)),
        Value::Record(r) => Some((number_of(r, &["x"])?, number_of(r, &["y"])?)),
        _ => None,
    }
}

fn anchor_of(value: &Value) -> Option<(f64, f64)> {
    if let Some(name) = value.as_str() {
        return Some(match name {
            "center" => (0.5, 0.5),
            "leading" | "left" => (0.0, 0.5),
            "trailing" | "right" => (1.0, 0.5),
            "top" => (0.5, 0.0),
            "bottom" => (0.5, 1.0),
            "topLeading" | "topLeft" => (0.0, 0.0),
            "topTrailing" | "topRight" => (1.0, 0.0),
            "bottomLeading" | "bottomLeft" => (0.0, 1.0),
            "bottomTrailing" | "bottomRight" => (1.0, 1.0),
            _ => return None,
        });
    }
    pair_of(value)
}

fn numbers(value: &Value) -> Vec<f64> {
    value.as_list().map(|l| l.iter().filter_map(Value::as_finite_double).collect()).unwrap_or_default()
}

fn dashes(value: &Value) -> (f64, f64, f64) {
    let (pattern, phase) = match value {
        Value::Record(r) => {
            (field(r, &["pattern", "value"]).map(numbers).unwrap_or_default(), number_of(r, &["phase"]))
        }
        v => (numbers(v), None),
    };
    let dash = pattern.first().copied().unwrap_or(0.0).max(0.0);
    let gap = pattern.get(1).copied().unwrap_or(dash).max(0.0);
    (dash, gap, phase.unwrap_or(0.0))
}

fn matrix_of(value: &Value) -> Option<[f64; 16]> {
    let list = match value {
        Value::Record(r) => numbers(field(r, &["matrix", "value"])?),
        v => numbers(v),
    };
    match list.len() {
        6 => {
            let [a, b, c, d, tx, ty] = [list[0], list[1], list[2], list[3], list[4], list[5]];
            Some([a, b, 0.0, 0.0, c, d, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, tx, ty, 0.0, 1.0])
        }
        16 => list.try_into().ok(),
        _ => None,
    }
}

pub(super) struct Describer<'a> {
    pub(super) props: &'a Props<'a>,
    pub(super) theme: &'a Theme,
    pub(super) scale: f64,
    pub(super) halves_up: bool,
    pub(super) context: &'a Context,
    pub(super) state: u32,
    pub(super) turned: bool,
}

impl Describer<'_> {
    fn color(&self, key: PropKey) -> Option<u32> {
        self.props.get(key).and_then(|v| self.theme.color(v))
    }

    fn shade(&self, key: PropKey) -> Option<(u32, Option<&str>)> {
        let value = self.props.get(key)?;
        Some((self.theme.color(value)?, value.as_str()))
    }

    fn token(&self, name: &str) -> u32 {
        self.theme.token(name).unwrap_or(0)
    }

    fn foreground(&self) -> Option<u32> {
        self.lit(PropKey::PressTint, PropKey::HoverTint)
            .and_then(|v| self.theme.color(v))
            .or_else(|| self.context.foreground.as_ref().and_then(|v| self.theme.color(v)))
    }

    fn lit(&self, pressed: PropKey, hovered: PropKey) -> Option<&Value> {
        let state = self.context.state;
        let p = &self.props;
        (state & IS_PRESSED != 0)
            .then(|| p.get(pressed))
            .flatten()
            .or_else(|| (state & (IS_HOVERED | IS_PRESSED) != 0).then(|| p.get(hovered)).flatten())
    }

    fn font(&self) -> (Font, f64) {
        self.theme.font(&self.context.font)
    }

    fn corners(&self, style: &mut Style) {
        let base = self.props.number(PropKey::CornerRadius).unwrap_or(0.0).max(0.0);
        style.corners = [base; 4];
        if let Some(Value::Record(r)) = self.props.get(PropKey::Corners) {
            let all = number_of(r, &["all"]).unwrap_or(base).max(0.0);
            let corner = |k: &str| number_of(r, &[k]).unwrap_or(all).max(0.0);
            style.corners =
                [corner("topLeading"), corner("topTrailing"), corner("bottomTrailing"), corner("bottomLeading")];
            if self.context.right_to_left {
                style.corners.swap(0, 1);
                style.corners.swap(2, 3);
            }
            style.smooth_corners = r.get("curve").and_then(Value::as_str) == Some("continuous");
        }
    }

    fn border(&self) -> Option<Border> {
        let (hovered, pressed) = (self.state & (IS_HOVERED | IS_PRESSED) != 0, self.state & IS_PRESSED != 0);
        let versions = [(PropKey::PressBorder, pressed), (PropKey::HoverBorder, hovered), (PropKey::BorderColor, true)];
        let found = versions.iter().filter(|v| v.1).find_map(|&(key, _)| {
            let value = self.props.get(key)?;
            Some((self.theme.color(value)?, self.theme.gradient(value)))
        });
        let (color, gradient) = found.unwrap_or_else(|| (self.token("separator"), None));
        let at_once = gradient.is_some() || versions[..2].iter().any(|v| self.props.get(v.0).is_some());
        let (dash, gap, dash_start) = self.props.get(PropKey::Dash).map(dashes).unwrap_or_default();
        let background_inside = self.props.text(PropKey::BorderBackground) == Some("inner");
        if let Some(Value::Record(r)) = self.props.get(PropKey::BorderSides) {
            let side = |k: &str| whole(number_of(r, &[k]).unwrap_or(0.0).max(0.0), self.scale, self.halves_up);
            let (left, right) =
                if self.context.right_to_left { ("trailing", "leading") } else { ("leading", "trailing") };
            let widths = [side(left), side("top"), side(right), side("bottom")];
            return widths.iter().any(|&w| w > 0.0).then_some(Border {
                color,
                widths,
                dash: 0.0,
                gap: 0.0,
                dash_start: 0.0,
                background_inside,
                gradient,
                at_once,
            });
        }
        let width = whole(self.props.number(PropKey::BorderWidth).unwrap_or(0.0), self.scale, self.halves_up);
        (width > 0.0).then_some(Border {
            color,
            widths: [width; 4],
            dash,
            gap,
            dash_start,
            background_inside,
            gradient,
            at_once,
        })
    }

    fn shadow(&self) -> Option<Shadow> {
        if let Some(Value::Record(r)) = self.props.get(PropKey::ShadowStyle) {
            let radius = number_of(r, &["radius"]).unwrap_or(6.0).max(0.0);
            let color = field(r, &["color"]).and_then(|v| self.theme.color(v)).unwrap_or(0xff00_0000);
            let strength = f64::from(color >> 24) / 255.0;
            return Some(Shadow {
                color: color | 0xff00_0000,
                opacity: number_of(r, &["opacity"]).unwrap_or(0.18).clamp(0.0, 1.0) * strength,
                radius,
                x: number_of(r, &["x"]).unwrap_or(0.0),
                y: number_of(r, &["y"]).unwrap_or(radius / 3.0),
            });
        }
        let radius = self.props.number(PropKey::Shadow)?;
        (radius > 0.0).then_some(Shadow { color: 0xff00_0000, opacity: 0.18, radius, x: 0.0, y: radius / 3.0 })
    }

    fn gradient(&self) -> Option<Gradient> {
        let Some(Value::Record(r)) = self.props.get(PropKey::Gradient) else { return None };
        let colors: Vec<u32> =
            field(r, &["colors"])?.as_list()?.iter().map(|c| self.theme.color(c).unwrap_or(0)).collect();
        if colors.is_empty() {
            return None;
        }
        let at = field(r, &["stops", "locations"]).map(numbers).unwrap_or_default();
        let last = (colors.len() - 1).max(1) as f64;
        let stops = colors
            .iter()
            .enumerate()
            .map(|(i, &c)| (at.get(i).copied().unwrap_or(i as f64 / last).clamp(0.0, 1.0), c))
            .collect();
        let center = field(r, &["center"]).and_then(pair_of).unwrap_or((0.5, 0.5));
        let (kind, start, end) = match r.get("type").and_then(Value::as_str) {
            Some("radial") => (GradientKind::Radial, center, (center.0 + 0.5, center.1 + 0.5)),
            Some("conic") => {
                let (sin, cos) = number_of(r, &["startAngle"]).unwrap_or(0.0).to_radians().sin_cos();
                (GradientKind::Conic, center, (center.0 + cos * 0.5, center.1 + sin * 0.5))
            }
            _ => match (field(r, &["start"]).and_then(pair_of), field(r, &["end"]).and_then(pair_of)) {
                (Some(s), Some(e)) => (GradientKind::Linear, s, e),
                _ => {
                    let (sin, cos) = number_of(r, &["angle"]).unwrap_or(90.0).to_radians().sin_cos();
                    (GradientKind::Linear, (0.5 - cos / 2.0, 0.5 - sin / 2.0), (0.5 + cos / 2.0, 0.5 + sin / 2.0))
                }
            },
        };
        let (start, end) = match (self.context.right_to_left, kind) {
            (false, _) => (start, end),
            (true, GradientKind::Radial) => ((1.0 - start.0, start.1), (1.5 - start.0, end.1)),
            (true, _) => ((1.0 - start.0, start.1), (1.0 - end.0, end.1)),
        };
        Some(Gradient { kind, start, end, stops })
    }

    pub(super) fn style(&self, kind: NodeKind, look: Kind) -> Style {
        let p = &self.props;
        let mut s = Style { opacity: p.number(PropKey::Opacity).unwrap_or(1.0).clamp(0.0, 1.0), ..Style::default() };
        if let Some(a) = p.get(PropKey::Anchor).and_then(anchor_of) {
            s.anchor = if self.context.right_to_left { (1.0 - a.0, a.1) } else { a };
        }
        let x = p.number(PropKey::OffsetX).unwrap_or(0.0);
        s.offset = (if self.turned { 0.0 - x } else { x }, p.number(PropKey::OffsetY).unwrap_or(0.0));
        let scale = p.number(PropKey::Scale).unwrap_or(1.0);
        s.scale = (scale * p.number(PropKey::ScaleX).unwrap_or(1.0), scale * p.number(PropKey::ScaleY).unwrap_or(1.0));
        s.rotation = p.number(PropKey::Rotation).unwrap_or(0.0);
        s.matrix = p.get(PropKey::Transform).and_then(matrix_of).map(Box::new);
        let mut named = None;
        s.background = match (kind, look) {
            (_, Kind::Path) => 0,
            (NodeKind::Divider, _) => self
                .color(PropKey::Foreground)
                .or_else(|| self.color(PropKey::Background))
                .unwrap_or_else(|| self.token("separator")),
            _ => {
                let own = match kind {
                    NodeKind::Rect | NodeKind::Circle => {
                        self.shade(PropKey::Background).or_else(|| self.shade(PropKey::Foreground))
                    }
                    _ => self.shade(PropKey::Background),
                };
                let backdrop = match p.get(PropKey::Backdrop) {
                    Some(Value::Record(r)) => field(r, &["material"]),
                    _ => None,
                };
                let is_field = look == Kind::Field;
                match (own, backdrop) {
                    (Some((color, name)), backdrop) => {
                        named = backdrop.and_then(Value::as_str).or(name);
                        color
                    }
                    (None, Some(name)) => {
                        named = name.as_str();
                        let color = self.theme.color(name);
                        color.unwrap_or_else(|| if is_field { self.token("surface") } else { 0 })
                    }
                    (None, None) if is_field => {
                        named = Some("surface");
                        self.token("surface")
                    }
                    (None, None) => 0,
                }
            }
        };
        let pressed = self.state & IS_PRESSED != 0;
        let hovered = self.state & (IS_HOVERED | IS_PRESSED) != 0;
        let lit = pressed.then(|| self.shade(PropKey::PressColor)).flatten();
        let lit = lit.or_else(|| hovered.then(|| self.shade(PropKey::HoverColor)).flatten());
        if let Some((color, name)) = lit {
            s.background = color;
            named = name;
        }
        if let Some(material) = named.and_then(|name| self.theme.material(name)) {
            s.material = material;
        }
        if pressed {
            if let Some(k) = p.number(PropKey::PressScale) {
                s.grow = (k, k);
            } else if [PropKey::PressColor, PropKey::HoverColor, PropKey::PressBorder, PropKey::HoverBorder]
                .iter()
                .all(|&key| p.get(key).is_none())
            {
                s.fade = p.number(PropKey::PressOpacity).unwrap_or(PRESS_OPACITY).clamp(0.0, 1.0);
            }
        }
        s.gradient = self.gradient().map(Box::new);
        if look != Kind::Path {
            s.border = self.border().map(Box::new);
        }
        s.shadow = self.shadow().map(Box::new);
        self.corners(&mut s);
        s.round = kind == NodeKind::Circle;
        s.clips = p.truthy(PropKey::Clip) || look == Kind::Scroll;
        s.mirrored = self.context.right_to_left && p.truthy(PropKey::FlipsForRightToLeft);
        s
    }

    fn swipe(&self) -> Option<Swipe> {
        let r = self.props.get(PropKey::Reveal)?.as_record()?;
        let runs = |p: &Prop| p.key == PropKey::OnReveal && matches!(p.value, PropValue::Action(_));
        if !self.props.props.iter().any(runs) {
            return None;
        }
        let actions = |key: &str| -> Vec<SwipeAction> {
            let Some(list) = r.get(key).and_then(Value::as_list) else { return Vec::new() };
            list.iter()
                .filter_map(Value::as_record)
                .map(|o| {
                    let text = |k: &str| o.get(k).and_then(Value::as_str).unwrap_or("").into();
                    let color = |k: &str| o.get(k).and_then(|v| self.theme.color(v)).unwrap_or(0);
                    let on = |k: &str| o.get(k).is_some_and(Value::is_truthy);
                    SwipeAction {
                        id: text("id"),
                        title: text("title"),
                        icon: text("icon"),
                        color: color("color"),
                        icon_color: color("iconColor"),
                        text_color: color("textColor"),
                        destructive: on("destructive"),
                        fill: on("fill"),
                    }
                })
                .collect()
        };
        let number = |k: &str, or: f64| r.get(k).and_then(Value::as_finite_double).unwrap_or(or);
        let swipe = Swipe {
            leading: actions("leading"),
            trailing: actions("trailing"),
            edge: number("edge", 0.0).max(0.0),
            trailing_inset: number("trailingInset", 0.0).max(0.0),
            pills: r.get("style").and_then(Value::as_str) == Some("pills"),
            surface: r.get("surface").and_then(|v| self.theme.color(v)).unwrap_or(0),
            surface_radius: number("surfaceRadius", 14.0).max(0.0),
            surface_inset: number("surfaceInset", 3.0).max(0.0),
        };
        (!swipe.leading.is_empty() || !swipe.trailing.is_empty()).then_some(swipe)
    }

    fn runs(&self, base: Font) -> Vec<Run> {
        let p = &self.props;
        let color = self.foreground().unwrap_or_else(|| self.token("text"));
        let mut flags = 0;
        if p.truthy(PropKey::Underline) {
            flags |= RUN_UNDERLINE;
        }
        if p.truthy(PropKey::Strikethrough) {
            flags |= RUN_STRIKETHROUGH;
        }
        let plain = |text: Rc<str>| Run {
            text,
            image: empty(),
            image_size: (0.0, 0.0),
            font: base.clone(),
            color,
            flags,
            link: empty(),
        };
        match p.get(PropKey::Spans).and_then(Value::as_list) {
            Some(spans) => {
                let link = self.theme.token("link").or_else(|| self.theme.token("accent")).unwrap_or(color);
                let mut runs: Vec<Run> =
                    spans.iter().filter_map(Value::as_record).map(|r| self.span(r, &plain, link)).collect();
                for i in 0..runs.len() {
                    let goes_on = i > 0 && runs[i - 1].flags & RUN_LINK != 0 && runs[i - 1].link == runs[i].link;
                    if runs[i].flags & RUN_LINK != 0 && !goes_on {
                        runs[i].flags |= RUN_STARTS_LINK;
                    }
                }
                runs
            }
            None => vec![plain(p.string(PropKey::Text))],
        }
    }

    fn span(&self, r: &Record, plain: &dyn Fn(Rc<str>) -> Run, link: u32) -> Run {
        let span = Span::of(r);
        let text = match span.text {
            Some(Value::String(s)) => s.clone(),
            Some(v) => v.text().into(),
            None => empty(),
        };
        let mut run = plain(text);
        if said(span.bold).is_some() {
            run.font.weight = BOLD;
        } else if let Some(w) = span.weight.and_then(weight) {
            run.font.weight = w;
        }
        if let Some(s) = span.size.and_then(font_size) {
            run.font.size = s.clamp(1.0, 200.0);
        }
        match span.italic {
            Some(v) if v.is_truthy() => run.font.flags |= ITALIC,
            Some(_) => run.font.flags &= !ITALIC,
            None => {}
        }
        let (mono, rounded) = match said(span.design) {
            Some(design) => (design.as_str() == Some("monospaced"), design.as_str() == Some("rounded")),
            None => (said(span.mono).is_some(), said(span.rounded).is_some()),
        };
        if mono {
            run.font.flags |= MONOSPACED;
        }
        if rounded {
            run.font.family = "rounded".into();
        }
        if said(span.strikethrough).or(said(span.strike)).is_some() {
            run.flags |= RUN_STRIKETHROUGH;
        }
        if said(span.underline).is_some() {
            run.flags |= RUN_UNDERLINE;
        }
        if said(span.spoiler).is_some() && self.state & IS_REVEALED == 0 {
            run.flags |= RUN_SPOILER;
        }
        let target = match span.link {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => Some(s.clone()),
            Some(v) => Some(v.text().into()),
        };
        if let Some(target) = target.filter(|t: &Rc<str>| !t.is_empty()) {
            run.flags |= RUN_LINK;
            run.color = link;
            run.link = target;
        }
        if let Some(c) = said(span.foreground).or(span.color).and_then(|c| self.theme.color(c)) {
            run.color = c;
        }
        if let Some(Value::String(image)) = span.image {
            run.image = image.clone();
            run.image_size = (run.font.size, run.font.size);
        }
        run
    }

    fn text(&self) -> Text {
        let p = &self.props;
        let (base, line_height) = self.font();
        let truncation = match p.text(PropKey::Truncation) {
            Some("middle") => Truncation::Middle,
            Some("head" | "start") => Truncation::Start,
            _ => Truncation::End,
        };
        let mut max_lines = p.number(PropKey::LineLimit).unwrap_or(0.0).clamp(0.0, u32::MAX as f64) as u32;
        if max_lines == 0 && truncation != Truncation::End {
            max_lines = 1;
        }
        Text {
            layout: 0,
            runs: self.runs(base),
            align: match p.text(PropKey::TextAlign) {
                Some("center") => Align::Center,
                Some("trailing" | "end") => Align::End,
                Some("natural") => Align::Natural,
                _ => Align::Start,
            },
            truncation,
            max_lines,
            line_height,
            right_to_left: self.context.right_to_left,
            wording: self.theme.wording(),
        }
    }

    fn path(&self) -> Option<PathLook> {
        let p = &self.props;
        let data = p.text(PropKey::PathData).filter(|d| !d.trim().is_empty())?;
        let shape = path::parse(data).unwrap_or_default();
        let width = whole(p.number(PropKey::BorderWidth).unwrap_or(0.0).max(0.0), self.scale, self.halves_up);
        let (line_from, line_to) = match p.get(PropKey::Stroke) {
            Some(Value::Record(r)) => {
                (number_of(r, &["start"]).unwrap_or(0.0), number_of(r, &["end", "value"]).unwrap_or(1.0))
            }
            Some(v) => (0.0, v.as_finite_double().unwrap_or(1.0)),
            None => (0.0, 1.0),
        };
        let (dash, gap, dash_start) = p.get(PropKey::Dash).map(dashes).unwrap_or_default();
        Some(PathLook {
            shape: Rc::new(shape),
            even_odd: p.text(PropKey::FillRule) == Some("evenOdd"),
            fill: self.color(PropKey::Background).or_else(|| self.color(PropKey::Foreground)).unwrap_or(0),
            line: if width > 0.0 {
                self.color(PropKey::BorderColor).unwrap_or_else(|| self.token("separator"))
            } else {
                0
            },
            line_width: width,
            line_end: match p.text(PropKey::LineCap) {
                Some("round") => LineEnd::Round,
                Some("square") => LineEnd::Square,
                _ => LineEnd::Flat,
            },
            line_join: match p.text(PropKey::LineJoin) {
                Some("round") => LineJoin::Round,
                Some("bevel") => LineJoin::Flat,
                _ => LineJoin::Sharp,
            },
            line_from: line_from.clamp(0.0, 1.0),
            line_to: line_to.clamp(0.0, 1.0),
            dash,
            gap,
            dash_start,
        })
    }

    fn control(&self, kind: NodeKind) -> Control {
        let p = &self.props;
        let value = p.get(PropKey::Binding).or_else(|| p.get(PropKey::Value));
        let number = value.and_then(Value::as_finite_double).unwrap_or(0.0);
        let control = match kind {
            NodeKind::Toggle => ControlKind::Switch,
            NodeKind::CheckBox => ControlKind::CheckBox,
            NodeKind::RadioButton => ControlKind::RadioButton,
            NodeKind::Slider => ControlKind::Slider,
            NodeKind::Spinner => ControlKind::Spinner,
            NodeKind::Segments => ControlKind::Segments,
            NodeKind::ComboBox => ControlKind::ComboBox,
            _ => ControlKind::Progress,
        };
        let value = if control.flips() { f64::from(value.is_some_and(Value::is_truthy)) } else { number };
        let titles = p
            .get(PropKey::Steps)
            .and_then(Value::as_list)
            .map(|l| {
                l.iter()
                    .map(|t| match t {
                        Value::String(s) => s.clone(),
                        Value::Record(r) => r.get("title").map(|t| Rc::from(t.text())).unwrap_or_else(|| "".into()),
                        v => v.text().into(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Control {
            kind: control,
            look: "".into(),
            value,
            mixed: control == ControlKind::CheckBox && p.get(PropKey::Markers).is_some_and(Value::is_truthy),
            min: p.number(PropKey::MinValue).unwrap_or(0.0),
            max: p.number(PropKey::MaxValue).unwrap_or(1.0),
            step: p.number(PropKey::Step).unwrap_or(0.0).max(0.0),
            ticks: p.number(PropKey::Ticks).unwrap_or(0.0).max(0.0),
            titles,
            tint: self.color(PropKey::Tint).or_else(|| self.color(PropKey::Foreground)).unwrap_or(0),
            wording: self.theme.wording(),
        }
    }

    fn field(&self, kind: NodeKind) -> Field {
        let p = &self.props;
        let text = match p.get(PropKey::Binding).or_else(|| p.get(PropKey::Text)) {
            Some(Value::String(s)) => s.clone(),
            Some(v) => v.text().into(),
            None => empty(),
        };
        let (font, _) = self.font();
        Field {
            text,
            placeholder: p.string(PropKey::Placeholder),
            searches: kind == NodeKind::SearchField,
            font,
            color: self.foreground().unwrap_or_else(|| self.token("text")),
            max_lines: p.number(PropKey::LineLimit).map_or(1, |n| n.clamp(0.0, u32::MAX as f64) as u32),
            max_length: p.number(PropKey::Limit).map_or(0, |n| n.clamp(0.0, u32::MAX as f64) as u32),
            secret: p.truthy(PropKey::Secure),
            wording: self.theme.wording(),
        }
    }

    pub(super) fn look(&self, kind: NodeKind, root: bool) -> Option<Look> {
        if !is_visual(kind) {
            return root.then(|| Look {
                kind: Kind::Group,
                flags: 0,
                name: empty(),
                style: None,
                content: Content::None,
                swipe: None,
                app: None,
            });
        }
        let p = &self.props;
        let path = match kind {
            NodeKind::Rect if p.get(PropKey::PathData).is_some() => self.path(),
            _ => None,
        };
        let (look, content) = match kind {
            _ if path.is_some() => (Kind::Path, Content::Path(path.unwrap_or_else(|| unreachable!()))),
            NodeKind::Text => (Kind::Text, Content::Text(self.text())),
            NodeKind::Image => {
                let tint = self.foreground().unwrap_or(0);
                let name = match self.lit(PropKey::PressImage, PropKey::HoverImage) {
                    Some(Value::String(name)) if !name.is_empty() => name.clone(),
                    _ => p.string(PropKey::Image),
                };
                let fit = match p.text(PropKey::ContentMode).unwrap_or("") {
                    "center" => Fit::Center,
                    "fill" | "aspectFill" => Fit::Fill,
                    "stretch" | "resize" => Fit::Stretch,
                    m if m.starts_with("slice") || m.starts_with("nine") || m.starts_with("viewport") => Fit::Stretch,
                    _ => Fit::Inside,
                };
                (Kind::Image, Content::Image { name, fit, tint })
            }
            NodeKind::Toggle
            | NodeKind::CheckBox
            | NodeKind::RadioButton
            | NodeKind::Slider
            | NodeKind::Progress
            | NodeKind::Spinner
            | NodeKind::Segments
            | NodeKind::ComboBox => (Kind::Control, Content::Control(self.control(kind))),
            NodeKind::TextField | NodeKind::SearchField => (Kind::Field, Content::Field(self.field(kind))),
            NodeKind::Scroll | NodeKind::Hscroll => {
                let mut flags = SCROLL_BOUNCES_START | SCROLL_BOUNCES_END;
                if kind == NodeKind::Hscroll {
                    flags |= SCROLL_ACROSS;
                }
                if p.truthy(PropKey::Pager) {
                    flags |= SCROLL_PAGES;
                }
                if p.get(PropKey::ScrollIndicators).is_some_and(|v| !v.is_truthy()) {
                    flags |= SCROLL_HIDES_BAR;
                }
                flags &= !match p.get(PropKey::Elastic) {
                    Some(Value::String(s)) => match &**s {
                        "" | "none" | "false" | "off" => SCROLL_BOUNCES_START | SCROLL_BOUNCES_END,
                        "top" => SCROLL_BOUNCES_END,
                        "bottom" => SCROLL_BOUNCES_START,
                        _ => 0,
                    },
                    Some(v) if !v.is_truthy() => SCROLL_BOUNCES_START | SCROLL_BOUNCES_END,
                    _ => 0,
                };
                let bar = p.get(PropKey::ScrollerInsets).and_then(Value::as_record).map_or((0.0, 0.0), |r| {
                    let side = |name: &str| r.get(name).and_then(Value::as_finite_double).unwrap_or(0.0);
                    (side("top"), side("bottom"))
                });
                (Kind::Scroll, Content::Scroll(Scroll { flags, bar, look: empty() }))
            }
            NodeKind::Vstack
            | NodeKind::Hstack
            | NodeKind::Zstack
            | NodeKind::Grid
            | NodeKind::Wrap
            | NodeKind::Button
            | NodeKind::Fits
            | NodeKind::List
            | NodeKind::Hlist
            | NodeKind::Rect
            | NodeKind::Circle
            | NodeKind::Divider => (Kind::Group, Content::None),
            NodeKind::Media => {
                let tint = self.color(PropKey::Tint).or_else(|| self.foreground()).unwrap_or(0);
                (
                    Kind::Content,
                    Content::Content { name: p.string(PropKey::Image), tint, wording: self.theme.wording() },
                )
            }
            other => {
                let tint = self.color(PropKey::Tint).or_else(|| self.foreground()).unwrap_or(0);
                (Kind::Content, Content::Content { name: other.name().into(), tint, wording: self.theme.wording() })
            }
        };
        let style = self.style(kind, look);
        let mut flags = 0;
        if self.context.disabled {
            flags |= IS_DISABLED;
        }
        if self.context.right_to_left {
            flags |= IS_RIGHT_TO_LEFT;
        }
        flags |= self.state & (IS_HOVERED | IS_PRESSED);
        Some(Look {
            kind: look,
            flags,
            name: p.string(PropKey::Id),
            style: (style != Style::default()).then(|| Box::new(style)),
            content,
            swipe: if look == Kind::Field { None } else { self.swipe().map(Box::new) },
            app: p.app(),
        })
    }
}

pub(super) fn takes_focus(node: &Node, props: &Props, look: &Look, in_row: bool) -> bool {
    let acts = |key| matches!(node.prop(key), Some(PropValue::Action(_)));
    let tapped = acts(PropKey::OnTap) || acts(PropKey::OnLongPress);
    let is_the_row_s = in_row
        && (node.kind.flips() || matches!(props.text(PropKey::AccessibilityRole), Some("checkBox" | "radioButton")));
    if is_the_row_s {
        return false;
    }
    match &look.content {
        Content::Field(_) => true,
        Content::Control(c) if matches!(c.kind, ControlKind::Progress | ControlKind::Spinner) => tapped,
        Content::Control(_) => {
            tapped || acts(PropKey::OnChange) || matches!(node.prop(PropKey::Binding), Some(PropValue::Binding(_)))
        }
        Content::Text(t) => tapped || t.runs.iter().any(|r| r.flags & RUN_LINK != 0),
        Content::Content { .. } => tapped || props.truthy(PropKey::TakesFocus) || props.truthy(PropKey::Focusable),
        _ => tapped || node.kind == NodeKind::Button,
    }
}

pub(super) fn styling(key: PropKey, path: bool) -> u8 {
    match key {
        PropKey::OffsetX
        | PropKey::OffsetY
        | PropKey::Opacity
        | PropKey::Rotation
        | PropKey::Scale
        | PropKey::ScaleX
        | PropKey::ScaleY => 2,
        PropKey::Anchor
        | PropKey::Backdrop
        | PropKey::BorderBackground
        | PropKey::BorderSides
        | PropKey::Clip
        | PropKey::CornerRadius
        | PropKey::Corners
        | PropKey::Gradient
        | PropKey::HoverBorder
        | PropKey::HoverColor
        | PropKey::PressBorder
        | PropKey::PressColor
        | PropKey::PressOpacity
        | PropKey::PressScale
        | PropKey::Shadow
        | PropKey::ShadowStyle
        | PropKey::Transform => 1,
        PropKey::Background | PropKey::BorderColor | PropKey::BorderWidth | PropKey::Dash if !path => 1,
        _ => 0,
    }
}

pub(super) fn placed(style: &mut Style, document: &Document, items: &Items, item: u32, turned: bool) {
    let (mut offset, mut scale, mut across, mut down) = ((0.0, 0.0), 1.0, 1.0, 1.0);
    let (mut rotation, mut opacity) = (0.0, 1.0);
    let own = items.values(item);
    let mut k = 0;
    for p in &document.nodes[items.node(item) as usize].props {
        let value = match &p.value {
            PropValue::Constant(c) => Some(c),
            PropValue::Expr(_) | PropValue::Binding(_) => {
                k += 1;
                own.get(k - 1)
            }
            _ => None,
        };
        let Some(n) = value.and_then(Value::as_finite_double) else { continue };
        match p.key {
            PropKey::OffsetX => offset.0 = n,
            PropKey::OffsetY => offset.1 = n,
            PropKey::Scale => scale = n,
            PropKey::ScaleX => across = n,
            PropKey::ScaleY => down = n,
            PropKey::Rotation => rotation = n,
            PropKey::Opacity => opacity = n,
            _ => {}
        }
    }
    style.offset = if turned { (0.0 - offset.0, offset.1) } else { offset };
    style.scale = (scale * across, scale * down);
    style.rotation = rotation;
    style.opacity = opacity.clamp(0.0, 1.0);
}
