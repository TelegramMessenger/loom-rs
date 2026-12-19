use crate::curve::{Shape, timing};
use crate::drawing::Style;
use crate::layout::Rect;
use crate::look::Theme;
use crate::motion::{BACKGROUND, BLUR, CORNERS, FRAME, OFFSET, OPACITY, ROTATION, SCALE, SHADOW};
use crate::{Record, Value};

pub const FOREGROUND: u32 = 11;
pub const STROKE: u32 = 16;

const MOST: usize = 128;
pub const ALL: u8 = 0b1111;
const NUMBERS: [(&str, u32, u8); 13] = [
    ("opacity", OPACITY, 0b1),
    ("scale", SCALE, 0b11),
    ("rotation", ROTATION, 0b1),
    ("x", OFFSET, 0b1),
    ("y", OFFSET, 0b10),
    ("width", FRAME, 0b100),
    ("height", FRAME, 0b1000),
    ("scaleX", SCALE, 0b1),
    ("scaleY", SCALE, 0b10),
    ("shadowOpacity", SHADOW, 0b1),
    ("blur", BLUR, 0b1),
    ("strokeStart", STROKE, 0b1),
    ("strokeEnd", STROKE, 0b10),
];
const COLORS: [(&str, &str, u32); 2] = [("background", "", BACKGROUND), ("foreground", "color", FOREGROUND)];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    pub at: f64,
    pub value: [f64; 4],
    pub curve: Shape,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub id: u64,
    pub item: u32,
    pub owner: u64,
    pub property: u32,
    pub components: u8,
    pub start: f64,
    pub duration: f64,
    pub times: f64,
    pub reverses: bool,
    pub keys: Vec<Key>,
}

impl Track {
    pub fn end(&self) -> f64 {
        self.start + self.duration * self.times
    }

    pub fn value(&self, now: f64) -> Option<[f64; 4]> {
        if now >= self.end() {
            return None;
        }
        if now <= self.start {
            return self.keys.first().map(|k| k.value);
        }
        let t = (now - self.start) / self.duration;
        let cycle = t.floor();
        let mut x = t - cycle;
        if self.reverses && cycle % 2.0 == 1.0 {
            x = 1.0 - x;
        }
        Some(sample(&self.keys, x))
    }
}

fn sample(keys: &[Key], x: f64) -> [f64; 4] {
    let next = keys.partition_point(|k| k.at <= x).clamp(1, keys.len() - 1);
    let (a, b) = (&keys[next - 1], &keys[next]);
    let span = b.at - a.at;
    let progress = if span > 0.0 { a.curve.at((x - a.at) / span) } else { 1.0 };
    std::array::from_fn(|c| a.value[c] + (b.value[c] - a.value[c]) * progress)
}

pub struct Timing {
    pub duration: f64,
    pub times: f64,
    pub reverses: bool,
    pub delay: f64,
}

pub struct Planned {
    pub property: u32,
    pub components: u8,
    pub keys: Vec<Key>,
}

struct Line {
    name: &'static str,
    property: u32,
    components: u8,
    values: Vec<[f64; 4]>,
}

fn color(c: u32) -> [f64; 4] {
    [c >> 24, (c >> 16) & 255, (c >> 8) & 255, c & 255].map(|v| f64::from(v) / 255.0)
}

fn corners(lines: &[Line], style: &Style, frame: Rect) -> Option<Line> {
    let sizes: Vec<&Line> = lines.iter().filter(|l| l.property == FRAME).collect();
    let count = sizes.first()?.values.len();
    if sizes.iter().any(|l| l.values.len() != count) || style.corners.iter().any(|c| *c != style.corners[0]) {
        return None;
    }
    let values: Vec<[f64; 4]> = (0..count)
        .map(|k| {
            let added = |side: usize| sizes.iter().map(|l| l.values[k][side]).sum::<f64>();
            style.corners_in((frame.width + added(2)).max(0.0), (frame.height + added(3)).max(0.0))
        })
        .collect();
    let still = style.corners_in(frame.width, frame.height);
    (values.iter().any(|v| *v != still)).then(|| Line {
        name: sizes[0].name,
        property: CORNERS,
        components: ALL,
        values,
    })
}

fn curve_of(value: Option<&Value>) -> Option<Shape> {
    value.and_then(timing)
}

pub fn plan(
    record: &Record,
    theme: &Theme,
    style: Option<&Style>,
    frame: Rect,
    turned: bool,
) -> Option<(Timing, Vec<Planned>)> {
    let mut lines: Vec<Line> = Vec::new();
    for (name, property, components) in NUMBERS {
        let Some(list) = record.get(name).and_then(Value::as_list) else { continue };
        let numbers: Vec<f64> = list.iter().take(MOST).filter_map(Value::as_finite_double).collect();
        if numbers.len() < 2 {
            continue;
        }
        let values = numbers
            .iter()
            .map(|&v| {
                let v = match name {
                    "width" => v - frame.width,
                    "height" => v - frame.height,
                    "x" if turned => -v,
                    "blur" => v.max(0.0),
                    "strokeStart" | "strokeEnd" => v.clamp(0.0, 1.0),
                    _ => v,
                };
                std::array::from_fn(|k| if components & 1 << k != 0 { v } else { 0.0 })
            })
            .collect();
        lines.push(Line { name, property, components, values });
    }
    if let Some(line) = style.and_then(|s| corners(&lines, s, frame)) {
        lines.push(line);
    }
    for (name, alias, property) in COLORS {
        let Some(list) = record.get(name).or_else(|| record.get(alias)).and_then(Value::as_list) else { continue };
        let colors: Vec<[f64; 4]> = list
            .iter()
            .take(MOST)
            .filter(|v| v.as_str().is_some())
            .map(|v| color(theme.color(v).unwrap_or(0)))
            .collect();
        if colors.len() >= 2 {
            lines.push(Line { name, property, components: ALL, values: colors });
        }
    }
    let count = lines.iter().map(|l| l.values.len()).max()?;
    let number = |key: &str| record.get(key).and_then(Value::as_finite_double);
    let times: Option<Vec<f64>> = record
        .get("times")
        .and_then(Value::as_list)
        .map(|t| t.iter().filter_map(Value::as_finite_double).map(|v| v.clamp(0.0, 1.0)).collect::<Vec<_>>())
        .filter(|t| t.len() == count);
    let repeat = match record.get("repeat") {
        Some(Value::Bool(on)) => {
            if *on {
                f64::INFINITY
            } else {
                0.0
            }
        }
        Some(v) => v.as_double().map_or(0.0, |r| r.clamp(0.0, 1_000_000.0)),
        None => 0.0,
    };
    let reverses = record.get("autoreverse").is_some_and(Value::is_truthy);
    let played = Timing {
        duration: number("duration").unwrap_or(1.0).clamp(0.01, 60.0),
        times: if repeat > 0.0 { repeat } else { 1.0 } * if reverses { 2.0 } else { 1.0 },
        reverses,
        delay: number("delay").unwrap_or(0.0).max(0.0),
    };
    let main = curve_of(record.get("curve")).unwrap_or(Shape::Linear);
    let curves: Vec<Shape> = record
        .get("curves")
        .and_then(Value::as_list)
        .map(|l| l.iter().take(64).map(|c| timing(c).unwrap_or(Shape::Linear)).collect())
        .unwrap_or_default();
    let keys_of = |line: &Line| -> Vec<Key> {
        let n = line.values.len();
        let own = match line.name {
            "foreground" => curve_of(record.get("foregroundCurve").or_else(|| record.get("colorCurve"))),
            name => curve_of(record.get(&format!("{name}Curve"))),
        };
        (0..n)
            .map(|i| Key {
                at: match &times {
                    Some(t) if t.len() == n => t[i],
                    _ => i as f64 / (n - 1) as f64,
                },
                value: line.values[i],
                curve: own.unwrap_or_else(|| if curves.is_empty() { main } else { curves[i.min(curves.len() - 1)] }),
            })
            .collect()
    };
    let mut planned: Vec<Planned> = Vec::new();
    for line in &lines {
        for p in planned.iter_mut().filter(|p| p.property == line.property) {
            p.components &= !line.components;
        }
        planned.push(Planned { property: line.property, components: line.components, keys: keys_of(line) });
    }
    planned.retain(|p| p.components != 0);
    Some((played, planned))
}
