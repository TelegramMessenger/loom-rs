use std::collections::HashMap;
use std::rc::Rc;

use crate::{ColorRef, PropKey, Value};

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

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Theme {
    pub colors: HashMap<Box<str>, u32>,
    pub fonts: HashMap<Box<str>, NamedFont>,
    pub dark: bool,
    pub less_motion: bool,
    pub screen_reader: bool,
    /// Seconds a press must last to become a hold; 0 for [`crate::pointer::LONG_PRESS`].
    pub hold_time: f64,
    /// Points a press must move to become a drag; 0 for [`crate::pointer::DRAG_START`].
    pub drag_distance: f64,
    /// What is pressed stays hovered until the release, wherever the pointer goes.
    pub hover_keeps_press: bool,
    /// A hovered item's parents that take hover themselves are hovered too, as Qt keeps a widget
    /// hovered while the pointer is over its children.
    pub hover_includes_parents: bool,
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

fn with_alpha(color: u32, opacity: f64) -> u32 {
    let alpha = (f64::from(color >> 24) * opacity.clamp(0.0, 1.0)).round() as u32;
    (color & 0x00ff_ffff) | (alpha << 24)
}

impl Theme {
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
        self.resolve(&ColorRef::parse(text)?)
    }

    pub fn font(&self, spec: &FontSpec) -> (Font, f64) {
        let named = spec
            .style
            .as_deref()
            .and_then(|s| self.fonts.get(s))
            .or_else(|| self.fonts.get("body"))
            .cloned()
            .unwrap_or(NamedFont { font: Font::body(), line_height: 0.0 });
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
