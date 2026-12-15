use crate::parse_double;
use crate::{Record, Value};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Linear,
    Bezier(f64, f64, f64, f64),
    Spring { mass: f64, stiffness: f64, damping: f64, length: f64 },
    Hold,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curve {
    pub shape: Shape,
    pub duration: f64,
    pub delay: f64,
}

pub const DEFAULT: Shape = Shape::Bezier(0.25, 0.1, 0.25, 1.0);
pub const EASE_IN: Shape = Shape::Bezier(0.42, 0.0, 1.0, 1.0);
pub const EASE_OUT: Shape = Shape::Bezier(0.0, 0.0, 0.58, 1.0);
pub const EASE_IN_OUT: Shape = Shape::Bezier(0.42, 0.0, 0.58, 1.0);

pub const LONGEST: f64 = 10.0;
const CRITICAL_SETTLING: f64 = 9.233413476451585;

impl Shape {
    pub fn named(name: &str) -> Option<Shape> {
        Some(match name {
            "linear" => Shape::Linear,
            "easeIn" => EASE_IN,
            "easeOut" => EASE_OUT,
            "easeInOut" => EASE_IN_OUT,
            "default" => DEFAULT,
            _ => return None,
        })
    }

    pub fn at(&self, x: f64) -> f64 {
        if x.is_nan() || x <= 0.0 {
            return 0.0;
        }
        if x >= 1.0 {
            return 1.0;
        }
        match *self {
            Shape::Linear => x,
            Shape::Bezier(x1, y1, x2, y2) => bezier_at(x1, y1, x2, y2, x),
            Shape::Spring { mass, stiffness, damping, length } => spring_at(mass, stiffness, damping, x * length),
            Shape::Hold => 0.0,
        }
    }
}

impl Curve {
    pub fn timed(shape: Shape, duration: f64) -> Curve {
        Curve { shape, duration, delay: 0.0 }
    }

    pub fn spring(mass: f64, stiffness: f64, damping: f64) -> Curve {
        let length = settling(mass, stiffness, damping);
        Curve { shape: Shape::Spring { mass, stiffness, damping, length }, duration: length, delay: 0.0 }
    }

    pub fn response(response: f64, bounce: f64) -> Curve {
        let stiffness = (2.0 * core::f64::consts::PI / response.max(0.05)).powi(2);
        let ratio = 1.0 - bounce.clamp(-1.0, 0.95);
        Curve::spring(1.0, stiffness, 2.0 * ratio * stiffness.sqrt())
    }

    pub fn named(name: &str) -> Option<Curve> {
        Some(match name {
            "spring" | "smooth" => Curve::response(0.5, 0.0),
            "bouncy" => Curve::response(0.5, 0.3),
            "snappy" => Curve::response(0.3, 0.15),
            "interactive" => Curve::response(0.15, 0.0),
            _ => return Shape::named(name).map(|shape| Curve::timed(shape, 0.25)),
        })
    }

    pub fn parse(value: &Value) -> Option<Curve> {
        let curve = match value {
            Value::Record(record) => from_record(record)?,
            Value::String(name) => {
                match Curve::named(name).or_else(|| cubic_bezier(name).map(|s| Curve::timed(s, 0.25))) {
                    Some(curve) => curve,
                    None => Curve::timed(DEFAULT, seconds(parse_double(name))?),
                }
            }
            Value::List(_) => Curve::timed(timing(value)?, 0.25),
            Value::Bool(on) => Curve::timed(DEFAULT, if *on { 0.25 } else { return None }),
            other => Curve::timed(DEFAULT, seconds(other.as_double())?),
        };
        (curve.duration > 0.0).then_some(curve)
    }
}

pub fn settling(mass: f64, stiffness: f64, damping: f64) -> f64 {
    let natural = (stiffness / mass).sqrt();
    let ratio = damping / (2.0 * (stiffness * mass).sqrt());
    let seconds = if ratio >= 1.0 {
        CRITICAL_SETTLING / natural
    } else if ratio > 0.0 {
        let envelope = 1000f64.ln() - 0.5 * (1.0 - ratio * ratio).ln();
        envelope.min(CRITICAL_SETTLING) / (ratio * natural)
    } else {
        2.0
    };
    if seconds.is_nan() { 2.0 } else { seconds.clamp(0.1, 4.0) }
}

pub fn timing(value: &Value) -> Option<Shape> {
    match value {
        Value::String(name) => Shape::named(name).or_else(|| cubic_bezier(name)),
        Value::List(items) if items.len() == 4 => {
            let n = |i: usize| items[i].as_double();
            clamped(n(0)?, n(1)?, n(2)?, n(3)?)
        }
        _ => None,
    }
}

fn from_record(record: &Record) -> Option<Curve> {
    let number = |key: &str| record.get(key).and_then(Value::as_finite_double);
    let delay = number("delay").map_or(0.0, |d| d.clamp(0.0, LONGEST));
    let mut curve = if let Some(response) = number("spring").or_else(|| number("response")) {
        Curve::response(response, number("bounce").unwrap_or(0.0))
    } else if let Some(stiffness) = number("stiffness") {
        let mass = number("mass").unwrap_or(1.0).max(0.01);
        let stiffness = stiffness.max(0.01);
        let damping = number("damping").unwrap_or(2.0 * (stiffness * mass).sqrt()).max(0.0);
        match (number("springDuration"), number("duration")) {
            (Some(length), Some(duration)) => {
                if length <= 0.0 || duration <= 0.0 {
                    return None;
                }
                let length = length.clamp(0.001, LONGEST);
                Curve::timed(Shape::Spring { mass, stiffness, damping, length }, duration.clamp(0.001, LONGEST))
            }
            _ => Curve::spring(mass, stiffness, damping),
        }
    } else {
        let given = record.get("curve");
        let named =
            given.and_then(Value::as_str).and_then(Curve::named).filter(|c| matches!(c.shape, Shape::Spring { .. }));
        let duration = number("duration").map(|d| d.clamp(0.0, LONGEST));
        match named {
            Some(spring) => Curve::timed(spring.shape, duration.unwrap_or(spring.duration)),
            None => Curve::timed(given.and_then(timing).unwrap_or(DEFAULT), duration.unwrap_or(0.25)),
        }
    };
    curve.delay = delay;
    Some(curve)
}

fn seconds(value: Option<f64>) -> Option<f64> {
    value.filter(|v| *v > 0.0).map(|v| v.min(LONGEST))
}

fn clamped(x1: f64, y1: f64, x2: f64, y2: f64) -> Option<Shape> {
    if !(x1.is_finite() && y1.is_finite() && x2.is_finite() && y2.is_finite()) {
        return None;
    }
    Some(Shape::Bezier(x1.clamp(0.0, 1.0), y1.clamp(-10.0, 10.0), x2.clamp(0.0, 1.0), y2.clamp(-10.0, 10.0)))
}

fn cubic_bezier(name: &str) -> Option<Shape> {
    let rest = after(name, "cubic")?;
    let rest = rest.strip_prefix('-').unwrap_or(rest);
    let inside = after(rest, "bezier(")?.strip_suffix(')')?;
    let mut numbers = [0.0; 4];
    let mut count = 0;
    for part in inside.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if count == 4 {
            return None;
        }
        numbers[count] = parse_double(part)?;
        count += 1;
    }
    if count != 4 {
        return None;
    }
    clamped(numbers[0], numbers[1], numbers[2], numbers[3])
}

fn after<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    text.get(..prefix.len()).is_some_and(|p| p.eq_ignore_ascii_case(prefix)).then(|| &text[prefix.len()..])
}

fn bezier_at(x1: f64, y1: f64, x2: f64, y2: f64, x: f64) -> f64 {
    let coord = |t: f64, a: f64, b: f64| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    let slope = |t: f64| {
        let u = 1.0 - t;
        3.0 * u * u * x1 + 6.0 * u * t * (x2 - x1) + 3.0 * t * t * (1.0 - x2)
    };
    let mut t = x;
    for _ in 0..8 {
        let error = coord(t, x1, x2) - x;
        if error.abs() < 1e-12 {
            return coord(t, y1, y2);
        }
        let d = slope(t);
        if d.abs() < 1e-6 {
            break;
        }
        t -= error / d;
        if !(0.0..=1.0).contains(&t) {
            break;
        }
    }
    let (mut lo, mut hi) = (0.0, 1.0);
    t = x;
    for _ in 0..64 {
        let v = coord(t, x1, x2);
        if (v - x).abs() < 1e-12 {
            break;
        }
        if v < x {
            lo = t;
        } else {
            hi = t;
        }
        t = 0.5 * (lo + hi);
    }
    coord(t, y1, y2)
}

fn spring_at(mass: f64, stiffness: f64, damping: f64, t: f64) -> f64 {
    let mass = mass.max(0.001);
    let natural = (stiffness.max(0.0) / mass).sqrt();
    if natural.is_nan() || natural <= 0.0 || !t.is_finite() {
        return 1.0;
    }
    let ratio = damping.max(0.0) / (2.0 * (stiffness * mass).sqrt());
    if ratio < 1.0 {
        let damped = natural * (1.0 - ratio * ratio).sqrt();
        let decay = ratio * natural;
        1.0 - (-decay * t).exp() * ((damped * t).cos() + decay / damped * (damped * t).sin())
    } else {
        1.0 - (-natural * t).exp() * (1.0 + natural * t)
    }
}
