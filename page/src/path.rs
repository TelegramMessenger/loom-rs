use std::f64::consts::PI;

pub const MOVE: u8 = 0;
pub const LINE: u8 = 1;
pub const CURVE: u8 = 2;
pub const CLOSE: u8 = 3;

const MOST_STEPS: usize = 100_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub steps: Vec<u8>,
    pub points: Vec<(f64, f64)>,
}

impl Shape {
    pub fn bounds(&self) -> Option<(f64, f64, f64, f64)> {
        let mut points = self.points.iter();
        let &(x, y) = points.next()?;
        let (mut left, mut top, mut right, mut bottom) = (x, y, x, y);
        for &(x, y) in points {
            left = left.min(x);
            top = top.min(y);
            right = right.max(x);
            bottom = bottom.max(y);
        }
        Some((left, top, right - left, bottom - top))
    }

    pub fn fitted(&self, width: f64, height: f64) -> Vec<(f64, f64)> {
        let Some((left, top, w, h)) = self.bounds() else { return Vec::new() };
        let scale = match (w > 0.0, h > 0.0) {
            (true, true) => (width / w).min(height / h),
            (true, false) => width / w,
            (false, true) => height / h,
            (false, false) => 1.0,
        };
        let (dx, dy) = ((width - w * scale) / 2.0, (height - h * scale) / 2.0);
        self.points.iter().map(|&(x, y)| ((x - left) * scale + dx, (y - top) * scale + dy)).collect()
    }

    fn step(&mut self, step: u8, points: &[(f64, f64)]) {
        self.steps.push(step);
        self.points.extend_from_slice(points);
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn skip(&mut self) {
        while self.at < self.bytes.len() && matches!(self.bytes[self.at], b' ' | b'\t' | b'\n' | b'\r' | b',') {
            self.at += 1;
        }
    }

    fn command(&mut self) -> Option<u8> {
        self.skip();
        let c = *self.bytes.get(self.at)?;
        if c.is_ascii_alphabetic() {
            self.at += 1;
            Some(c)
        } else {
            None
        }
    }

    fn has_number(&mut self) -> bool {
        self.skip();
        self.bytes.get(self.at).is_some_and(|c| c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.'))
    }

    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let c = *self.bytes.get(self.at)?;
        self.at += 1;
        match c {
            b'0' => Some(false),
            b'1' => Some(true),
            _ => None,
        }
    }

    fn number(&mut self) -> Option<f64> {
        self.skip();
        let start = self.at;
        let digits = |r: &mut Self| {
            let from = r.at;
            while r.at < r.bytes.len() && r.bytes[r.at].is_ascii_digit() {
                r.at += 1;
            }
            r.at > from
        };
        if matches!(self.bytes.get(self.at), Some(b'-' | b'+')) {
            self.at += 1;
        }
        let whole = digits(self);
        let mut fraction = false;
        if self.bytes.get(self.at) == Some(&b'.') {
            self.at += 1;
            fraction = digits(self);
        }
        if !whole && !fraction {
            return None;
        }
        if matches!(self.bytes.get(self.at), Some(b'e' | b'E')) {
            let mark = self.at;
            self.at += 1;
            if matches!(self.bytes.get(self.at), Some(b'-' | b'+')) {
                self.at += 1;
            }
            if !digits(self) {
                self.at = mark;
            }
        }
        let n: f64 = core::str::from_utf8(&self.bytes[start..self.at]).ok()?.parse().ok()?;
        n.is_finite().then_some(n)
    }

    fn pair(&mut self) -> Option<(f64, f64)> {
        Some((self.number()?, self.number()?))
    }
}

fn arc(
    shape: &mut Shape,
    from: (f64, f64),
    radii: (f64, f64),
    rotation: f64,
    large: bool,
    sweep: bool,
    to: (f64, f64),
) {
    let (mut rx, mut ry) = (radii.0.abs(), radii.1.abs());
    if rx == 0.0 || ry == 0.0 || from == to {
        shape.step(LINE, &[to]);
        return;
    }
    let (sin, cos) = (rotation * PI / 180.0).sin_cos();
    let (hx, hy) = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
    let (x1, y1) = (cos * hx + sin * hy, -sin * hx + cos * hy);
    let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lambda > 1.0 {
        rx *= lambda.sqrt();
        ry *= lambda.sqrt();
    }
    let numerator = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let denominator = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut root = (numerator / denominator).max(0.0).sqrt();
    if large == sweep {
        root = -root;
    }
    let (cx1, cy1) = (root * rx * y1 / ry, -root * ry * x1 / rx);
    let (cx, cy) = (cos * cx1 - sin * cy1 + (from.0 + to.0) / 2.0, sin * cx1 + cos * cy1 + (from.1 + to.1) / 2.0);
    let angle = |ux: f64, uy: f64, vx: f64, vy: f64| {
        let a = (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
        if a.is_finite() { a } else { 0.0 }
    };
    let start = angle(1.0, 0.0, (x1 - cx1) / rx, (y1 - cy1) / ry);
    let mut delta = angle((x1 - cx1) / rx, (y1 - cy1) / ry, (-x1 - cx1) / rx, (-y1 - cy1) / ry);
    if !sweep && delta > 0.0 {
        delta -= 2.0 * PI;
    } else if sweep && delta < 0.0 {
        delta += 2.0 * PI;
    }
    let pieces = (delta.abs() / (PI / 2.0)).ceil().max(1.0) as usize;
    let step = delta / pieces as f64;
    let k = 4.0 / 3.0 * (step / 4.0).tan();
    let point = |t: f64| {
        let (s, c) = t.sin_cos();
        (cx + rx * c * cos - ry * s * sin, cy + rx * c * sin + ry * s * cos)
    };
    let tangent = |t: f64| {
        let (s, c) = t.sin_cos();
        (-rx * s * cos - ry * c * sin, -rx * s * sin + ry * c * cos)
    };
    let mut t = start;
    for i in 0..pieces {
        let next = if i + 1 == pieces { start + delta } else { t + step };
        let (p0, d0) = (point(t), tangent(t));
        let (p1, d1) = (if i + 1 == pieces { to } else { point(next) }, tangent(next));
        shape.step(CURVE, &[(p0.0 + k * d0.0, p0.1 + k * d0.1), (p1.0 - k * d1.0, p1.1 - k * d1.1), p1]);
        t = next;
    }
}

pub fn parse(data: &str) -> Option<Shape> {
    let mut reader = Reader { bytes: data.as_bytes(), at: 0 };
    let mut shape = Shape::default();
    let mut at = (0.0, 0.0);
    let mut start = (0.0, 0.0);
    let mut control: Option<(u8, (f64, f64))> = None;
    let mut command = None;
    loop {
        if shape.steps.len() > MOST_STEPS {
            return None;
        }
        if let Some(c) = reader.command() {
            command = Some(c);
        } else if !reader.has_number() {
            reader.skip();
            return (reader.at == reader.bytes.len() && !shape.steps.is_empty()).then_some(shape);
        }
        let c = command?;
        let relative = c.is_ascii_lowercase();
        let offset = |p: (f64, f64), at: (f64, f64)| if relative { (p.0 + at.0, p.1 + at.1) } else { p };
        let upper = c.to_ascii_uppercase();
        let mut next_control = None;
        match upper {
            b'M' => {
                at = offset(reader.pair()?, at);
                start = at;
                shape.step(MOVE, &[at]);
                command = Some(if relative { b'l' } else { b'L' });
            }
            b'L' => {
                at = offset(reader.pair()?, at);
                shape.step(LINE, &[at]);
            }
            b'H' => {
                let x = reader.number()?;
                at = (if relative { at.0 + x } else { x }, at.1);
                shape.step(LINE, &[at]);
            }
            b'V' => {
                let y = reader.number()?;
                at = (at.0, if relative { at.1 + y } else { y });
                shape.step(LINE, &[at]);
            }
            b'C' | b'S' => {
                let first = if upper == b'C' {
                    offset(reader.pair()?, at)
                } else {
                    match control {
                        Some((b'C', c)) => (2.0 * at.0 - c.0, 2.0 * at.1 - c.1),
                        _ => at,
                    }
                };
                let second = offset(reader.pair()?, at);
                let end = offset(reader.pair()?, at);
                shape.step(CURVE, &[first, second, end]);
                next_control = Some((b'C', second));
                at = end;
            }
            b'Q' | b'T' => {
                let q = if upper == b'Q' {
                    offset(reader.pair()?, at)
                } else {
                    match control {
                        Some((b'Q', c)) => (2.0 * at.0 - c.0, 2.0 * at.1 - c.1),
                        _ => at,
                    }
                };
                let end = offset(reader.pair()?, at);
                let first = (at.0 + 2.0 / 3.0 * (q.0 - at.0), at.1 + 2.0 / 3.0 * (q.1 - at.1));
                let second = (end.0 + 2.0 / 3.0 * (q.0 - end.0), end.1 + 2.0 / 3.0 * (q.1 - end.1));
                shape.step(CURVE, &[first, second, end]);
                next_control = Some((b'Q', q));
                at = end;
            }
            b'A' => {
                let radii = reader.pair()?;
                let rotation = reader.number()?;
                let large = reader.flag()?;
                let sweep = reader.flag()?;
                let end = offset(reader.pair()?, at);
                arc(&mut shape, at, radii, rotation, large, sweep, end);
                at = end;
            }
            b'Z' => {
                shape.step(CLOSE, &[]);
                at = start;
                command = None;
            }
            _ => return None,
        }
        control = next_control;
        if shape.steps.first() != Some(&MOVE) {
            return None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_command() {
        let shape = parse("M0 0 h10 v10 H0 Z m 20 0 l5,5 c1 1 2 2 3 3 s4 4 5 5 q1 1 2 2 t3 3 a5 5 0 0 1 10 0").unwrap();
        assert_eq!(shape.steps, [MOVE, LINE, LINE, LINE, CLOSE, MOVE, LINE, CURVE, CURVE, CURVE, CURVE, CURVE, CURVE]);
        assert_eq!(shape.points[4], (20.0, 0.0));
        assert_eq!(shape.points[6], (26.0, 6.0));
        assert_eq!(shape.points[9], (29.0, 9.0));
        let end = *shape.points.last().unwrap();
        assert!((end.0 - 48.0).abs() < 1e-9 && (end.1 - 18.0).abs() < 1e-9, "{end:?}");
        assert_eq!(
            parse("M1e1-2.5.5.5"),
            Some(Shape { steps: vec![MOVE, LINE], points: vec![(10.0, -2.5), (0.5, 0.5)] })
        );
        assert_eq!(parse("L1 1"), None);
        assert_eq!(parse("M1 1 X"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn a_half_circle_arc_passes_through_its_middle() {
        let shape = parse("M0 0 A10 10 0 0 1 20 0").unwrap();
        let &(x, y) = &shape.points[3];
        assert!((x - 10.0).abs() < 1e-9 && (y + 10.0).abs() < 1e-9, "{x} {y}");
    }

    #[test]
    fn a_path_fits_its_frame_keeping_its_ratio() {
        let shape = parse("M10 10 L30 20").unwrap();
        assert_eq!(shape.fitted(100.0, 100.0), [(0.0, 25.0), (100.0, 75.0)]);
    }
}
