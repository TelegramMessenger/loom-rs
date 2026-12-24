use crate::curve::{Curve, EASE_IN_OUT, EASE_OUT, LONGEST, Shape, settling};

pub const FADE: u32 = 6;
pub const SHIFT: u32 = 7;
pub const GROW: u32 = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move {
    pub property: u32,
    pub value: [f64; 4],
    pub curve: Curve,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moves {
    list: [Option<Move>; 3],
}

impl Moves {
    fn push(&mut self, property: u32, value: [f64; 2], curve: Curve) {
        if let Some(free) = self.list.iter_mut().find(|m| m.is_none()) {
            *free = Some(Move { property, value: [value[0], value[1], 0.0, 0.0], curve });
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &Move> {
        self.list.iter().flatten()
    }

    fn turned(mut self, turned: bool) -> Moves {
        if turned {
            for m in self.list.iter_mut().flatten().filter(|m| m.property == SHIFT) {
                m.value[0] = -m.value[0];
            }
        }
        self
    }

    pub fn is_empty(&self) -> bool {
        self.list[0].is_none()
    }
}

pub struct Owner {
    pub curve: Option<Curve>,
    pub given: Option<Curve>,
    pub level: f64,
    pub size: (f64, f64),
    pub right: f64,
    pub turned: bool,
}

struct Side<'a> {
    name: &'a str,
    scale: Option<f64>,
    curve: Curve,
    spring: bool,
    named: bool,
    drift: f64,
}

fn number(text: &str) -> Option<f64> {
    text.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn soft(duration: f64) -> Curve {
    Curve::timed(Shape::Spring { mass: 3.0, stiffness: 1000.0, damping: 500.0, length: 0.5 }, duration.max(0.001))
}

fn bounce(duration: f64) -> Curve {
    Curve::timed(
        Shape::Spring { mass: 5.0, stiffness: 900.0, damping: 88.0, length: settling(5.0, 900.0, 88.0) },
        duration,
    )
}

fn side<'a>(text: &'a str, owner: &Owner) -> Side<'a> {
    let (kind, extra) = text.split_once('+').unwrap_or((text, ""));
    let drift = extra.split('+').find_map(|p| p.strip_prefix('x').and_then(number)).unwrap_or(0.0);
    let mut parts = kind.splitn(3, '/');
    let kind = parts.next().unwrap_or("");
    let duration = parts.next().and_then(number);
    let named = parts.next().filter(|c| ["linear", "easeIn", "easeOut", "easeInOut", "spring"].contains(c));
    let (name, scale) = match kind.split_once('@') {
        Some((name, scale)) => (name, number(scale)),
        None => (kind, None),
    };
    let soft_kind = matches!(name, "softGrow" | "softGrowHold" | "softShrink" | "nativeSoftGrow" | "nativeSoftShrink");
    let curve = match duration {
        Some(d) => Curve::timed(named.and_then(Shape::named).unwrap_or(EASE_IN_OUT), d.clamp(0.0, LONGEST)),
        None if soft_kind => Curve::timed(EASE_IN_OUT, 0.3),
        None => owner.curve.or(owner.given).unwrap_or(Curve::timed(EASE_IN_OUT, 0.2)),
    };
    Side { name, scale, curve, spring: named == Some("spring"), named: named.is_some(), drift }
}

fn slide(name: &str) -> Option<((f64, f64), bool)> {
    let (base, fade) = match name.strip_suffix("Fade") {
        Some(base) => (base, true),
        None => (name, false),
    };
    let direction = match base {
        "slideRight" => (1.0, 0.0),
        "slideLeft" => (-1.0, 0.0),
        "slideBottom" => (0.0, 1.0),
        "slideTop" => (0.0, -1.0),
        _ => return None,
    };
    Some((direction, fade))
}

fn slide_offset(direction: (f64, f64), distance: Option<f64>, size: (f64, f64)) -> [f64; 2] {
    let along = if direction.0 != 0.0 { size.0 } else { size.1 };
    let length = distance.unwrap_or(along).max(0.0);
    [direction.0 * length, direction.1 * length]
}

fn slid(moves: &mut Moves, s: &Side, direction: (f64, f64), fade: bool, owner: &Owner) {
    let offset = slide_offset(direction, s.scale, owner.size);
    let duration = s.curve.duration;
    moves.push(SHIFT, offset, if s.spring { soft(duration) } else { s.curve });
    if fade {
        moves.push(FADE, [0.0; 2], if s.spring { Curve::timed(EASE_OUT, duration) } else { s.curve });
    }
}

fn fading(s: &Side) -> Curve {
    if s.spring { soft(s.curve.duration) } else { s.curve }
}

pub fn appear(transition: &str, owner: &Owner) -> Moves {
    appearing(transition, owner).turned(owner.turned)
}

fn appearing(transition: &str, owner: &Owner) -> Moves {
    let mut moves = Moves::default();
    let s = side(transition.split_once('|').map_or(transition, |(a, _)| a), owner);
    let linear = |d| Curve::timed(Shape::Linear, d);
    if let Some((direction, fade)) = slide(s.name) {
        slid(&mut moves, &s, direction, fade, owner);
        return moves;
    }
    match s.name {
        "none" => {}
        "softGrow" | "softGrowHold" | "nativeSoftGrow" => {
            let g = s.scale.unwrap_or(0.1);
            moves.push(GROW, [g, g], soft(s.curve.duration));
            moves.push(FADE, [0.0; 2], Curve::timed(EASE_OUT, 0.2));
        }
        "grow" | "springGrow" => {
            let g = s.scale.unwrap_or(0.2);
            moves.push(GROW, [g, g], if s.name == "springGrow" { bounce(s.curve.duration) } else { s.curve });
            moves.push(FADE, [0.0; 2], s.curve);
        }
        "fade" | "opacity" => {
            let is_curved = s.named || owner.curve.or(owner.given).is_some();
            let curve = if is_curved { fading(&s) } else { linear(owner.level.max(0.2)) };
            moves.push(FADE, [0.0; 2], curve);
        }
        "scale" | "pop" => {
            moves.push(GROW, [0.6, 0.6], Curve::spring(1.0, 100.0, 14.0));
            moves.push(FADE, [0.0; 2], linear(0.2));
        }
        "bounce" => {
            let g = s.scale.unwrap_or(0.1);
            moves.push(GROW, [g, g], bounce(0.3));
            moves.push(FADE, [0.0; 2], Curve::timed(EASE_OUT, 0.2));
        }
        "slideLeading" => {
            moves.push(SHIFT, [-owner.right, 0.0], Curve::timed(EASE_OUT, 0.2));
            moves.push(FADE, [0.0; 2], Curve::timed(EASE_OUT, 0.2));
        }
        "slide" => {
            moves.push(SHIFT, [0.0, 12.0], Curve::timed(EASE_OUT, 0.25));
            moves.push(FADE, [0.0; 2], linear(0.25));
        }
        _ if owner.level > 0.0 => {
            moves.push(FADE, [0.0; 2], owner.given.unwrap_or(Curve::timed(EASE_OUT, owner.level)));
        }
        _ => {}
    }
    moves
}

pub fn exit(transition: &str, owner: &Owner) -> Moves {
    exiting(transition, owner).turned(owner.turned)
}

fn exiting(transition: &str, owner: &Owner) -> Moves {
    let mut moves = Moves::default();
    let Some((_, text)) = transition.split_once('|') else {
        let linear = (owner.level > 0.0).then(|| owner.given.unwrap_or(Curve::timed(Shape::Linear, owner.level)));
        let curve = if matches!(transition, "fade" | "opacity") && owner.curve.is_some() {
            owner.curve
        } else if linear.is_some() || transition.is_empty() {
            linear
        } else {
            appear(transition, owner).iter().find(|m| m.property == FADE).map(|m| m.curve)
        };
        if let Some(curve) = curve {
            moves.push(FADE, [0.0; 2], curve);
        }
        return moves;
    };
    if text == "none" {
        return moves;
    }
    let s = side(text, owner);
    if let Some((direction, fade)) = slide(s.name) {
        slid(&mut moves, &s, direction, fade, owner);
        return moves;
    }
    let soft_kind =
        matches!(s.name, "softGrow" | "softGrowHold" | "softShrink" | "nativeSoftGrow" | "nativeSoftShrink");
    moves.push(FADE, [0.0; 2], if soft_kind { Curve::timed(EASE_OUT, 0.2) } else { fading(&s) });
    match s.name {
        "softShrink" | "nativeSoftShrink" => {
            let g = s.scale.unwrap_or(0.1);
            moves.push(GROW, [g, g], soft(s.curve.duration));
        }
        "shrink" | "springShrink" => {
            let g = s.scale.unwrap_or(0.2);
            moves.push(GROW, [g, g], if s.name == "springShrink" { bounce(s.curve.duration) } else { s.curve });
        }
        _ => {}
    }
    if s.drift != 0.0 {
        moves.push(SHIFT, [s.drift, 0.0], s.curve);
    }
    moves
}

pub fn content(name: &str, height: f64) -> (Moves, Moves) {
    let curve = Curve::timed(EASE_OUT, 0.22);
    let (mut out, mut into) = (Moves::default(), Moves::default());
    match name {
        "push" | "pushDown" => {
            out.push(SHIFT, [0.0, height], curve);
            into.push(SHIFT, [0.0, -height], curve);
        }
        "pushUp" => {
            out.push(SHIFT, [0.0, -height], curve);
            into.push(SHIFT, [0.0, height], curve);
        }
        _ => {
            out.push(FADE, [0.0; 2], curve);
            into.push(FADE, [0.0; 2], curve);
        }
    }
    (out, into)
}

pub fn press(property: u32, down: bool) -> Curve {
    if property == GROW { bounce(0.3) } else { Curve::timed(Shape::Linear, if down { 0.05 } else { 0.2 }) }
}
