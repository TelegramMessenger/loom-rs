use std::collections::HashMap;
use std::rc::Rc;

use crate::declared::{Declared, Misfit, kind};
use crate::{ColorRef, Document, PropKey, Value};

pub const ENVIRONMENT_SLOT: &str = "env.";

pub const ITALIC: u32 = 1;
pub const MONOSPACED: u32 = 2;
pub const EVEN_DIGITS: u32 = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    pub family: Rc<str>,
    pub size: f64,
    pub weight: u32,
    pub flags: u32,
}

impl Font {
    pub fn body() -> Font {
        Font { family: "".into(), size: 13.0, weight: 400, flags: 0 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NamedFont {
    pub font: Font,
    pub line_height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EdgeGradient {
    pub from: Edge,
    pub length: f64,
    pub share: bool,
    pub stops: Vec<(f64, u32)>,
}

impl EdgeGradient {
    pub fn recolored(&self, with: impl Fn(u32) -> u32) -> Rc<EdgeGradient> {
        let stops = self.stops.iter().map(|&(at, color)| (at, with(color))).collect();
        Rc::new(EdgeGradient { stops, ..*self })
    }
}

#[derive(Debug, PartialEq)]
struct Worded {
    text_scale: f64,
    language: Rc<str>,
}

#[derive(Clone, Debug, Default)]
pub struct Wording(Option<Rc<Worded>>);

impl PartialEq for Wording {
    fn eq(&self, other: &Wording) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b) || a == b,
            (None, None) => true,
            _ => false,
        }
    }
}

impl Wording {
    pub fn new(text_scale: f64, language: &str) -> Wording {
        let is_usual = text_scale == 1.0 && language.is_empty();
        Wording((!is_usual).then(|| Rc::new(Worded { text_scale, language: language.into() })))
    }

    pub fn text_scale(&self) -> f64 {
        self.0.as_ref().map_or(1.0, |w| w.text_scale)
    }

    pub fn language(&self) -> &str {
        self.0.as_ref().map_or("", |w| &w.language)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surroundings {
    pub wording: Wording,
    pub high_contrast: bool,
    pub power_saving: bool,
    pub active: bool,
    pub assets: u64,
    pub values: Vec<(Box<str>, Value)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Theme {
    pub colors: HashMap<Box<str>, u32>,
    pub gradients: HashMap<Box<str>, Rc<EdgeGradient>>,
    pub materials: HashMap<Box<str>, Rc<str>>,
    pub fonts: HashMap<Box<str>, NamedFont>,
    pub dark: bool,
    pub right_to_left: bool,
    pub less_motion: bool,
    pub screen_reader: bool,
    pub hold_time: f64,
    pub drag_distance: f64,
    pub hover_keeps_press: bool,
    pub hover_includes_parents: bool,
    pub halves_up: bool,
    pub around: Option<Rc<Surroundings>>,
}

fn argb(rgba: u32) -> u32 {
    rgba.rotate_right(8)
}

fn brightness(color: u32, factor: f64) -> u32 {
    let channel = |shift: u32| f64::from((color >> shift) & 0xff) / 255.0;
    let (r, g, b) = (channel(16), channel(8), channel(0));
    let max = r.max(g).max(b);
    if max <= 0.0 {
        return color;
    }
    let scale = (max * factor).clamp(0.0, 1.0) / max;
    let byte = |v: f64| ((v * scale).clamp(0.0, 1.0) * 255.0).round() as u32;
    (color & 0xff00_0000) | (byte(r) << 16) | (byte(g) << 8) | byte(b)
}

fn is_plain_name(color: &str) -> bool {
    let is_name = !color.contains(['|', '@', '#']) && color.len() <= ColorRef::MAX_LENGTH;
    is_name && !matches!(color, "" | "clear" | "none")
}

fn with_alpha(color: u32, opacity: f64) -> u32 {
    let alpha = (f64::from(color >> 24) * opacity.clamp(0.0, 1.0)).round() as u32;
    (color & 0x00ff_ffff) | (alpha << 24)
}

impl Theme {
    pub fn wording(&self) -> Wording {
        self.around.as_ref().map(|a| a.wording.clone()).unwrap_or_default()
    }

    pub fn language(&self) -> &str {
        self.around.as_ref().map_or("", |a| a.wording.language())
    }

    pub(crate) fn assets(&self) -> u64 {
        self.around.as_ref().map_or(0, |a| a.assets)
    }

    pub(crate) fn looks_like(&self, other: &Theme) -> bool {
        self.dark == other.dark
            && self.right_to_left == other.right_to_left
            && self.less_motion == other.less_motion
            && self.screen_reader == other.screen_reader
            && self.halves_up == other.halves_up
            && self.colors == other.colors
            && self.gradients == other.gradients
            && self.materials == other.materials
            && self.fonts == other.fonts
    }

    fn value(&self, name: &str) -> Option<Value> {
        let around = self.around.as_deref();
        Some(match name {
            "dark" => Value::Bool(self.dark),
            "rtl" => Value::Bool(self.right_to_left),
            "highContrast" => Value::Bool(around?.high_contrast),
            "powerSaving" => Value::Bool(around?.power_saving),
            "active" => Value::Bool(around?.active),
            "textScale" => Value::Double(around?.wording.text_scale()),
            _ => around?.values.iter().find(|(own, _)| **own == *name)?.1.clone(),
        })
    }

    pub(crate) fn read_by(&self, document: &Document) -> Vec<(usize, Value)> {
        let states = document.state.iter().enumerate();
        let read = states.filter_map(|(slot, state)| {
            let name = state.name.strip_prefix(ENVIRONMENT_SLOT)?;
            Some((slot, self.value(name).unwrap_or_else(|| state.initial.clone())))
        });
        read.collect()
    }

    pub fn misfit(&self, document: &Document) -> Option<String> {
        document.state.iter().find_map(|state| {
            let name = state.name.strip_prefix(ENVIRONMENT_SLOT)?;
            let value = self.value(name)?;
            let Misfit { path, given, wanted } = match Declared::find(&document.meta, name) {
                Some(declared) => declared.misfit(&value)?,
                None => {
                    let (wanted, given) = (kind(&state.initial), kind(&value));
                    let is_wrong = !state.initial.is_null() && wanted != given;
                    is_wrong.then(|| Misfit { path: String::new(), given: given.into(), wanted: wanted.into() })?
                }
            };
            Some(format!("the environment gives {given} for `{name}{path}`, which is {wanted} in the page"))
        })
    }

    pub fn token(&self, name: &str) -> Option<u32> {
        if let Some(&c) = self.colors.get(name) {
            return Some(c);
        }
        if let Some(base) = name.strip_suffix(".darker") {
            return self.colors.get(base).map(|&c| brightness(c, 0.85));
        }
        if let Some(base) = name.strip_suffix(".lighter") {
            return self.colors.get(base).map(|&c| brightness(c, 1.15));
        }
        None
    }

    fn resolve(&self, color: &ColorRef) -> Option<u32> {
        match color {
            ColorRef::Rgba(v) => Some(argb(*v)),
            ColorRef::Token(name) => self.token(name),
            ColorRef::Themed(light, dark) => self.resolve(if self.dark { dark } else { light }),
            ColorRef::Alpha(base, opacity) => self.resolve(base).map(|c| with_alpha(c, *opacity)),
        }
    }

    pub fn color(&self, value: &Value) -> Option<u32> {
        let text = value.as_str()?;
        if text == "clear" {
            return Some(0);
        }
        if is_plain_name(text) {
            return self.token(text);
        }
        self.resolve(&ColorRef::parse(text)?)
    }

    pub fn gradient(&self, value: &Value) -> Option<Rc<EdgeGradient>> {
        if self.gradients.is_empty() {
            return None;
        }
        self.shade(&ColorRef::parse(value.as_str()?)?)
    }

    pub fn material(&self, color: &str) -> Option<Rc<str>> {
        if self.materials.is_empty() {
            return None;
        }
        if is_plain_name(color) {
            return self.materials.get(color).cloned();
        }
        self.material_of(&ColorRef::parse(color)?)
    }

    fn material_of(&self, color: &ColorRef) -> Option<Rc<str>> {
        match color {
            ColorRef::Token(name) => self.materials.get(&**name).cloned(),
            ColorRef::Themed(light, dark) => self.material_of(if self.dark { dark } else { light }),
            ColorRef::Rgba(_) | ColorRef::Alpha(..) => None,
        }
    }

    fn shade(&self, color: &ColorRef) -> Option<Rc<EdgeGradient>> {
        match color {
            ColorRef::Rgba(_) => None,
            ColorRef::Token(name) => {
                if self.colors.contains_key(&**name) {
                    return self.gradients.get(&**name).cloned();
                }
                let scaled = |end: &str, factor: f64| {
                    let base = self.gradients.get(name.strip_suffix(end)?)?;
                    Some(base.recolored(|c| brightness(c, factor)))
                };
                scaled(".darker", 0.85).or_else(|| scaled(".lighter", 1.15))
            }
            ColorRef::Themed(light, dark) => self.shade(if self.dark { dark } else { light }),
            ColorRef::Alpha(base, opacity) => Some(self.shade(base)?.recolored(|c| with_alpha(c, *opacity))),
        }
    }

    pub fn font(&self, spec: &FontSpec) -> (Font, f64) {
        let named = spec
            .style
            .as_deref()
            .and_then(|s| self.fonts.get(s))
            .or_else(|| self.fonts.get("body"))
            .cloned()
            .unwrap_or_else(|| NamedFont { font: Font::body(), line_height: 0.0 });
        let mut font = named.font;
        if let Some(size) = spec.size {
            font.size = size;
        }
        if let Some(weight) = spec.weight {
            font.weight = weight;
        }
        match spec.design.as_deref() {
            Some("monospaced" | "mono") => font.flags |= MONOSPACED,
            Some(design @ ("rounded" | "serif")) => font.family = design.into(),
            _ => {}
        }
        match spec.monospaced {
            Some(true) => font.flags |= MONOSPACED,
            Some(false) => font.flags &= !MONOSPACED,
            None => {}
        }
        match spec.italic {
            Some(true) => font.flags |= ITALIC,
            Some(false) => font.flags &= !ITALIC,
            None => {}
        }
        if spec.digits == Some(true) {
            font.flags |= EVEN_DIGITS;
        }
        let line_height = match spec.line_height {
            Some(LineHeight::Points(p)) => p,
            Some(LineHeight::Multiple(m)) => m * font.size,
            None if spec.size.is_none() => named.line_height,
            None => 0.0,
        };
        (font, line_height)
    }
}

pub fn weight(value: &Value) -> Option<u32> {
    if let Some(n) = value.as_finite_double() {
        return Some(n.round().clamp(100.0, 900.0) as u32);
    }
    Some(match value.as_str()? {
        "ultraLight" => 100,
        "thin" => 200,
        "light" => 300,
        "regular" => 400,
        "medium" => 500,
        "semibold" => 600,
        "bold" => 700,
        "heavy" => 800,
        "black" => 900,
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LineHeight {
    Points(f64),
    Multiple(f64),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FontSpec {
    pub style: Option<Rc<str>>,
    pub size: Option<f64>,
    pub weight: Option<u32>,
    pub monospaced: Option<bool>,
    pub italic: Option<bool>,
    pub digits: Option<bool>,
    pub design: Option<Rc<str>>,
    pub line_height: Option<LineHeight>,
}

pub fn font_size(value: &Value) -> Option<f64> {
    value.as_finite_double().map(|s| s.clamp(0.0, 1000.0))
}

impl FontSpec {
    pub fn is_empty(&self) -> bool {
        *self == FontSpec::default()
    }

    pub fn take(&mut self, key: PropKey, value: &Value) -> bool {
        match key {
            PropKey::Font => match value {
                Value::String(s) => self.style = Some(s.clone()),
                v => self.size = font_size(v),
            },
            PropKey::FontSize => self.size = font_size(value),
            PropKey::FontWeight => self.weight = weight(value),
            PropKey::FontDesign => self.design = value.as_str().map(Rc::from),
            PropKey::Monospaced => match value {
                Value::String(s) if &**s == "digits" => self.digits = Some(true),
                v => self.monospaced = Some(v.is_truthy()),
            },
            PropKey::Italic => self.italic = Some(value.is_truthy()),
            PropKey::LineHeight => self.line_height = value.as_finite_double().map(LineHeight::Multiple),
            PropKey::LineHeightPoints => self.line_height = value.as_finite_double().map(LineHeight::Points),
            _ => return false,
        }
        true
    }

    pub fn merged(&self, parent: &FontSpec) -> FontSpec {
        let own_style = self.style.is_some();
        FontSpec {
            style: self.style.clone().or_else(|| parent.style.clone()),
            size: self.size.or(if own_style { None } else { parent.size }),
            weight: self.weight.or(if own_style { None } else { parent.weight }),
            monospaced: self.monospaced.or(parent.monospaced),
            italic: self.italic.or(parent.italic),
            digits: if self.monospaced.is_none() { self.digits.or(parent.digits) } else { self.digits },
            design: self.design.clone().or_else(|| parent.design.clone()),
            line_height: self.line_height.or(parent.line_height),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme() -> Theme {
        let mut theme = Theme::default();
        theme.colors.insert("accent".into(), 0xff00_80ff);
        theme.colors.insert("text".into(), 0xff10_2030);
        theme
    }

    #[test]
    fn colours_resolve_through_the_theme() {
        let theme = theme();
        let color = |s: &str| theme.color(&Value::string(s));
        assert_eq!(color("#102030"), Some(0xff10_2030));
        assert_eq!(color("#10203080"), Some(0x8010_2030));
        assert_eq!(color("accent"), Some(0xff00_80ff));
        assert_eq!(color("accent@0.5"), Some(0x8000_80ff));
        assert_eq!(color("text|accent"), Some(0xff10_2030));
        assert_eq!(color("clear"), Some(0));
        assert_eq!(color("highlight"), None);
        assert_eq!(color("accent.darker"), Some(0xff00_6dd9));
        let dark = Theme { dark: true, ..theme };
        assert_eq!(dark.color(&Value::string("text|accent")), Some(0xff00_80ff));
    }

    #[test]
    fn a_style_drops_the_size_it_inherits() {
        let mut parent = FontSpec::default();
        parent.take(PropKey::FontSize, &Value::Int(20));
        parent.take(PropKey::FontWeight, &Value::Int(650));
        let mut child = FontSpec::default();
        child.take(PropKey::Font, &Value::string("headline"));
        let merged = child.merged(&parent);
        assert_eq!((merged.size, merged.weight), (None, None));
        assert_eq!(parent.weight, Some(650));
        let mut theme = Theme::default();
        theme.fonts.insert(
            "headline".into(),
            NamedFont { font: Font { family: "".into(), size: 15.0, weight: 600, flags: 0 }, line_height: 20.0 },
        );
        let (font, line_height) = theme.font(&merged);
        assert_eq!((font.size, font.weight, line_height), (15.0, 600, 20.0));
        assert_eq!(theme.font(&FontSpec::default()).0, Font::body());
    }
}
