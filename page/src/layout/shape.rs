use super::{COORDINATE, INF, NONE};
use crate::items::{Items, NO_ITEM};
use crate::{Document, NodeKind, PropKey, PropValue, Value};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Insets {
    pub(super) top: f64,
    pub(super) leading: f64,
    pub(super) bottom: f64,
    pub(super) trailing: f64,
}

impl Insets {
    fn all(p: f64) -> Insets {
        Insets { top: p, leading: p, bottom: p, trailing: p }
    }

    pub(super) fn h(&self) -> f64 {
        self.leading + self.trailing
    }

    pub(super) fn v(&self) -> f64 {
        self.top + self.bottom
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Side {
    Start,
    #[default]
    Center,
    End,
    Stretch,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Justify {
    #[default]
    Center,
    Start,
    End,
    Between,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Baseline {
    #[default]
    None,
    First,
    Last,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Shape {
    pub(super) width: Option<f64>,
    pub(super) height: Option<f64>,
    pub(super) width_part: Option<f64>,
    pub(super) height_part: Option<f64>,
    pub(super) min_width: Option<f64>,
    pub(super) max_width: Option<f64>,
    pub(super) min_height: Option<f64>,
    pub(super) max_height: Option<f64>,
    pub(super) padding: Insets,
    pub(super) margin: Option<Insets>,
    pub(super) grow: f64,
    pub(super) priority: f64,
    pub(super) aspect: Option<f64>,
    pub(super) spacing: Option<f64>,
    pub(super) align: Option<(Side, Side, Baseline)>,
    pub(super) align_self: Option<(Side, Side)>,
    pub(super) justify: Justify,
    pub(super) columns: u32,
    pub(super) grid: bool,
    pub(super) row_spacing: Option<f64>,
    pub(super) min_cell_width: f64,
    pub(super) cell_height: f64,
    pub(super) compact: bool,
    pub(super) pager: bool,
    pub(super) scene: bool,
    pub(super) hidden: bool,
    pub(super) inset_top: f64,
    pub(super) inset_bottom: f64,
    pub(super) bottom: bool,
    pub(super) centred: bool,
    pub(super) sticky: u8,
    pub(super) section: bool,
    pub(super) load_more: bool,
    pub(super) selection: i64,
    pub(super) scroll_slot: u32,
    pub(super) geometry_slot: u32,
}

impl Default for Shape {
    fn default() -> Shape {
        Shape {
            width: None,
            height: None,
            width_part: None,
            height_part: None,
            min_width: None,
            max_width: None,
            min_height: None,
            max_height: None,
            padding: Insets::default(),
            margin: None,
            grow: 0.0,
            priority: 0.0,
            aspect: None,
            spacing: None,
            align: None,
            align_self: None,
            justify: Justify::Center,
            columns: 2,
            grid: false,
            row_spacing: None,
            min_cell_width: 0.0,
            cell_height: 0.0,
            compact: false,
            pager: false,
            scene: false,
            hidden: false,
            inset_top: 0.0,
            inset_bottom: 0.0,
            bottom: false,
            centred: false,
            sticky: 0,
            section: false,
            load_more: false,
            selection: 0,
            scroll_slot: NONE,
            geometry_slot: NONE,
        }
    }
}

fn slot(v: &Value) -> u32 {
    v.as_int().and_then(|s| u32::try_from(s).ok()).unwrap_or(NONE)
}

pub(crate) fn number(v: f64) -> Value {
    if !v.is_finite() {
        Value::Int(0)
    } else if v == v.round() && v.abs() < 1e15 {
        Value::Int(v as i64)
    } else {
        Value::Double(v)
    }
}

pub(crate) fn whole(v: f64, scale: f64, halves_up: bool) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return v;
    }
    let scale = if scale > 0.0 && scale.is_finite() { scale } else { 1.0 };
    let nudge = if halves_up { 1e-6 } else { -0.01 };
    (v.abs() * scale + nudge).round().max(1.0).copysign(v) / scale
}

pub(super) fn down(v: f64, scale: f64) -> f64 {
    if !v.is_finite() {
        return v;
    }
    (v * scale + 1e-6).floor() / scale
}

pub(super) fn half_down(v: f64, scale: f64) -> f64 {
    if !v.is_finite() {
        return v;
    }
    (v * scale - 0.5 - 1e-6).ceil() / scale
}

fn finite(v: &Value) -> Option<f64> {
    v.as_finite_double().map(|d| d.clamp(-COORDINATE, COORDINATE))
}

pub(super) fn length(v: &Value) -> Option<f64> {
    if matches!(v.as_str(), Some("infinity" | "fill" | "inf")) {
        return Some(INF);
    }
    let d = v.as_double()?;
    if d.is_nan() {
        return None;
    }
    Some(if d == INF { INF } else { d.clamp(-COORDINATE, COORDINATE) })
}

fn part(v: &Value) -> Option<f64> {
    let n: f64 = v.as_str()?.strip_suffix('%')?.parse().ok()?;
    (n.is_finite() && n >= 0.0).then(|| n.min(1000.0) / 100.0)
}

fn side(text: &str, axis: usize) -> Side {
    let across = axis == 0;
    match text {
        "" => Side::Start,
        "center" | "middle" => Side::Center,
        "stretch" | "fill" => Side::Stretch,
        "leading" => {
            if across {
                Side::Start
            } else {
                Side::Center
            }
        }
        "trailing" => {
            if across {
                Side::End
            } else {
                Side::Center
            }
        }
        "top" => {
            if across {
                Side::Center
            } else {
                Side::Start
            }
        }
        "bottom" => {
            if across {
                Side::Center
            } else {
                Side::End
            }
        }
        "topLeading" => Side::Start,
        "topTrailing" => {
            if across {
                Side::End
            } else {
                Side::Start
            }
        }
        "bottomLeading" => {
            if across {
                Side::Start
            } else {
                Side::End
            }
        }
        "bottomTrailing" => Side::End,
        _ => {
            let t = text.to_lowercase();
            let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
            if t == "center" || t == "middle" {
                Side::Center
            } else if t == "stretch" || t == "fill" {
                Side::Stretch
            } else if across {
                if has(&["leading", "start", "left"]) {
                    Side::Start
                } else if has(&["trailing", "end", "right"]) {
                    Side::End
                } else {
                    Side::Center
                }
            } else if t.contains("top") {
                Side::Start
            } else if t.contains("bottom") {
                Side::End
            } else {
                Side::Center
            }
        }
    }
}

impl Shape {
    fn take(&mut self, key: PropKey, v: &Value) {
        let inset = |v: &Value| finite(v).unwrap_or(0.0);
        match key {
            PropKey::Spacing => self.spacing = finite(v),
            PropKey::Align => {
                self.align = if v.is_null() {
                    None
                } else {
                    let t = v.as_text();
                    let baseline = match v.as_str() {
                        Some("firstBaseline" | "baseline") => Baseline::First,
                        Some("lastBaseline") => Baseline::Last,
                        _ => Baseline::None,
                    };
                    Some((side(&t, 0), side(&t, 1), baseline))
                }
            }
            PropKey::Padding => self.padding = Insets::all(inset(v)),
            PropKey::PaddingH => {
                let p = inset(v);
                self.padding.leading = p;
                self.padding.trailing = p;
            }
            PropKey::PaddingV => {
                let p = inset(v);
                self.padding.top = p;
                self.padding.bottom = p;
            }
            PropKey::PaddingTop => self.padding.top = inset(v),
            PropKey::PaddingBottom => self.padding.bottom = inset(v),
            PropKey::PaddingLeading => self.padding.leading = inset(v),
            PropKey::PaddingTrailing => self.padding.trailing = inset(v),
            PropKey::Width => match part(v) {
                Some(p) => {
                    self.width = None;
                    self.width_part = Some(p);
                }
                None => {
                    self.width = length(v);
                    self.width_part = None;
                }
            },
            PropKey::Height => match part(v) {
                Some(p) => {
                    self.height = None;
                    self.height_part = Some(p);
                }
                None => {
                    self.height = length(v);
                    self.height_part = None;
                }
            },
            PropKey::MinWidth => self.min_width = length(v),
            PropKey::MaxWidth => self.max_width = length(v),
            PropKey::MinHeight => self.min_height = length(v),
            PropKey::MaxHeight => self.max_height = length(v),
            PropKey::Grow => self.grow = finite(v).unwrap_or(if v.is_truthy() { 1.0 } else { 0.0 }),
            PropKey::Columns => {
                self.columns = v.as_int().unwrap_or(2).clamp(1, 64) as u32;
                self.grid = true;
            }
            PropKey::RowSpacing => self.row_spacing = finite(v),
            PropKey::MinCellWidth => {
                self.min_cell_width = finite(v).unwrap_or(0.0).max(0.0);
                self.grid = true;
            }
            PropKey::CellHeight => self.cell_height = finite(v).unwrap_or(0.0).max(0.0),
            PropKey::Hidden => self.hidden = v.is_truthy(),
            PropKey::Aspect => self.aspect = finite(v),
            PropKey::Priority => self.priority = finite(v).unwrap_or(0.0),
            PropKey::Compact => self.compact = v.is_truthy(),
            PropKey::Pager => self.pager = v.is_truthy(),
            PropKey::Justify => {
                self.centred = v.as_str() == Some("center");
                self.justify = match v.as_text().as_ref() {
                    "start" | "top" | "leading" => Justify::Start,
                    "end" | "bottom" | "trailing" => Justify::End,
                    "spaceBetween" => Justify::Between,
                    _ => Justify::Center,
                }
            }
            PropKey::Margin => {
                let p = inset(v);
                self.margin = if p == 0.0 { None } else { Some(Insets::all(p)) };
            }
            PropKey::MarginH => self.edit_margin(|m| {
                let p = inset(v);
                m.leading = p;
                m.trailing = p;
            }),
            PropKey::MarginV => self.edit_margin(|m| {
                let p = inset(v);
                m.top = p;
                m.bottom = p;
            }),
            PropKey::MarginTop => self.edit_margin(|m| m.top = inset(v)),
            PropKey::MarginBottom => self.edit_margin(|m| m.bottom = inset(v)),
            PropKey::MarginLeading => self.edit_margin(|m| m.leading = inset(v)),
            PropKey::MarginTrailing => self.edit_margin(|m| m.trailing = inset(v)),
            PropKey::AlignSelf => self.align_self = v.as_str().map(|t| (side(t, 0), side(t, 1))),
            PropKey::ContentInsets => {
                let side = |name: &str| v.as_record().and_then(|r| r.get(name)).and_then(finite).unwrap_or(0.0);
                self.inset_top = side("top");
                self.inset_bottom = side("bottom");
            }
            PropKey::Anchor => self.bottom = v.as_str() == Some("bottom"),
            PropKey::Sticky => {
                self.sticky = match v.as_str() {
                    Some("fixed") => 2,
                    _ if v.is_truthy() => 1,
                    _ => 0,
                }
            }
            PropKey::Section => self.section = v.is_truthy(),
            PropKey::Scene3d => self.scene = !v.is_null(),
            PropKey::LoadMore => self.load_more = !matches!(v, Value::Null),
            PropKey::Value | PropKey::Binding => self.selection = finite(v).map_or(0, |s| s as i64),
            PropKey::ScrollBinding => self.scroll_slot = slot(v),
            PropKey::GeometryBinding => self.geometry_slot = slot(v),
            _ => {}
        }
    }

    fn edit_margin(&mut self, edit: impl FnOnce(&mut Insets)) {
        let mut m = self.margin.unwrap_or_default();
        edit(&mut m);
        self.margin = if m == Insets::default() { None } else { Some(m) };
    }

    pub(super) fn rounded(&self, scale: f64, halves_up: bool) -> Shape {
        let l = |v: f64| whole(v, scale, halves_up);
        let o = |v: Option<f64>| v.map(l);
        let insets =
            |i: Insets| Insets { top: l(i.top), leading: l(i.leading), bottom: l(i.bottom), trailing: l(i.trailing) };
        Shape {
            width: o(self.width),
            height: o(self.height),
            min_width: o(self.min_width),
            max_width: o(self.max_width),
            min_height: o(self.min_height),
            max_height: o(self.max_height),
            padding: insets(self.padding),
            margin: self.margin.map(insets),
            spacing: o(self.spacing),
            row_spacing: o(self.row_spacing),
            min_cell_width: l(self.min_cell_width),
            cell_height: l(self.cell_height),
            inset_top: l(self.inset_top),
            inset_bottom: l(self.inset_bottom),
            ..*self
        }
    }

    pub(super) fn tallest(&self) -> f64 {
        [self.height, self.max_height].into_iter().flatten().filter(|v| v.is_finite()).fold(self.cell_height, f64::max)
    }

    pub(super) fn broadest(&self) -> f64 {
        [self.width, self.max_width].into_iter().flatten().filter(|v| v.is_finite()).fold(0.0, f64::max)
    }

    pub(super) fn gives_its_height(&self, offered: f64) -> bool {
        [self.height, self.max_height].iter().flatten().any(|v| v.is_finite())
            || self.has_the_height_of_its_width(offered)
    }

    pub(super) fn has_the_height_of_its_width(&self, offered: f64) -> bool {
        let has_a_width =
            self.width.is_some() || offered.is_finite() && (self.width_part.is_some() || self.max_width == Some(INF));
        has_a_width && self.aspect.is_some_and(|a| a > 0.0)
    }

    pub(super) fn boxed(&self) -> bool {
        self.margin.is_some() || self.width_part.is_some() || self.height_part.is_some()
    }

    pub(super) fn alignment(&self, axis: usize) -> Side {
        match self.align {
            None => Side::Center,
            Some((x, y, _)) => {
                if axis == 0 {
                    x
                } else {
                    y
                }
            }
        }
    }

    pub(super) fn listed(&self) -> bool {
        self.sticky != 0 || self.load_more || self.scroll_slot != NONE || self.geometry_slot != NONE
    }

    pub(super) fn baseline(&self) -> Baseline {
        self.align.map_or(Baseline::None, |a| a.2)
    }
}

pub(super) fn measured(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::Text
            | NodeKind::Image
            | NodeKind::Media
            | NodeKind::Toggle
            | NodeKind::CheckBox
            | NodeKind::RadioButton
            | NodeKind::Spinner
            | NodeKind::Slider
            | NodeKind::Progress
            | NodeKind::Segments
            | NodeKind::ComboBox
            | NodeKind::TextField
            | NodeKind::SearchField
    )
}

pub(super) fn draws_inside(kind: NodeKind) -> bool {
    !matches!(
        kind,
        NodeKind::Vstack
            | NodeKind::Hstack
            | NodeKind::Zstack
            | NodeKind::Grid
            | NodeKind::Wrap
            | NodeKind::Button
            | NodeKind::Fits
            | NodeKind::Group
            | NodeKind::Conditional
            | NodeKind::ForEach
            | NodeKind::Bind
            | NodeKind::List
            | NodeKind::Hlist
            | NodeKind::Scroll
            | NodeKind::Hscroll
            | NodeKind::Spacer
            | NodeKind::Divider
            | NodeKind::Rect
            | NodeKind::Circle
            | NodeKind::Svg
    )
}

pub(super) fn rows_around(items: &Items, item: u32) -> impl Iterator<Item = (u32, u64)> {
    std::iter::successors(Some(item), |&at| Some(items.parent(at)).filter(|&around| around != NO_ITEM))
        .filter(|&at| items.is_row(at))
        .map(|row| (items.parent(row), items.row_index(row)))
}

pub(super) fn template_of(items: &Items, item: u32) -> u32 {
    if items.is_row(item) { NONE } else { items.node(item) }
}

pub(super) fn shape_of(document: &Document, items: &Items, item: u32) -> Shape {
    let mut shape = Shape::default();
    if items.is_row(item) {
        shape.hidden = items.is_shut(item);
        return shape;
    }
    let own = items.values(item);
    let mut k = 0;
    for p in &document.nodes[items.node(item) as usize].props {
        let value = match &p.value {
            PropValue::Constant(c) => c,
            PropValue::Expr(_) | PropValue::Binding(_) => {
                k += 1;
                match own.get(k - 1) {
                    Some(v) => v,
                    None => continue,
                }
            }
            _ => continue,
        };
        shape.take(p.key, value);
    }
    if !shape.pager {
        shape.selection = 0;
    } else if let Some(page) = items.page_of(item) {
        shape.selection = page as i64;
    }
    shape
}
