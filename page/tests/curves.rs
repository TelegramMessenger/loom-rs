use loom_page::Value;
use loom_page::curve::{Curve, DEFAULT, EASE_IN, EASE_IN_OUT, EASE_OUT, Shape, settling};
use loom_page::json;

fn parse(text: &str) -> Option<Curve> {
    Curve::parse(&json::parse(text).unwrap())
}

fn spring(mass: f64, stiffness: f64, damping: f64, length: f64) -> Shape {
    Shape::Spring { mass, stiffness, damping, length }
}

fn close(a: f64, b: f64, within: f64) -> bool {
    (a - b).abs() <= within
}

fn same(found: Curve, expected: Curve) -> bool {
    let shapes = match (found.shape, expected.shape) {
        (Shape::Bezier(a, b, c, d), Shape::Bezier(e, f, g, h)) => {
            close(a, e, 1e-9) && close(b, f, 1e-9) && close(c, g, 1e-9) && close(d, h, 1e-9)
        }
        (
            Shape::Spring { mass, stiffness, damping, length },
            Shape::Spring { mass: m, stiffness: k, damping: c, length: l },
        ) => close(mass, m, 1e-9) && close(stiffness, k, 5e-4) && close(damping, c, 5e-4) && close(length, l, 1e-5),
        (a, b) => a == b,
    };
    shapes && close(found.duration, expected.duration, 1e-5) && close(found.delay, expected.delay, 1e-9)
}

#[test]
fn swift_answers() {
    let timed = |shape, duration| Curve { shape, duration, delay: 0.0 };
    let sprung = |mass, stiffness, damping, length| Curve {
        shape: spring(mass, stiffness, damping, length),
        duration: length,
        delay: 0.0,
    };
    let cases = [
        ("0.3", timed(DEFAULT, 0.3)),
        ("0.25", timed(DEFAULT, 0.25)),
        ("true", timed(DEFAULT, 0.25)),
        ("\"spring\"", sprung(1.0, 157.914, 25.133, 0.734772)),
        ("\"smooth\"", sprung(1.0, 157.914, 25.133, 0.734772)),
        ("\"bouncy\"", sprung(1.0, 157.914, 17.593, 0.823562)),
        ("\"snappy\"", sprung(1.0, 438.649, 35.605, 0.424029)),
        ("\"interactive\"", sprung(1.0, 1754.596, 83.776, 0.220432)),
        ("\"easeIn\"", timed(EASE_IN, 0.25)),
        ("\"easeOut\"", timed(EASE_OUT, 0.25)),
        ("\"easeInOut\"", timed(EASE_IN_OUT, 0.25)),
        ("\"linear\"", timed(Shape::Linear, 0.25)),
        (r#"{"duration": 0.5, "curve": "easeIn"}"#, timed(EASE_IN, 0.5)),
        (r#"{"duration": 0.5, "curve": [0.3, 1.4, 0.6, 1]}"#, timed(Shape::Bezier(0.3, 1.4, 0.6, 1.0), 0.5)),
        (
            r#"{"duration": 0.5, "curve": "cubic-bezier(2, -20, 0.5, 1)"}"#,
            timed(Shape::Bezier(1.0, -10.0, 0.5, 1.0), 0.5),
        ),
        (r#"{"duration": 0.4, "delay": 0.1}"#, Curve { shape: DEFAULT, duration: 0.4, delay: 0.1 }),
        (r#"{"spring": 0.4, "bounce": 0.2}"#, sprung(1.0, 246.74, 25.133, 0.590352)),
        (r#"{"spring": 0.4, "bounce": -0.5}"#, sprung(1.0, 246.74, 47.124, 0.587817)),
        (r#"{"stiffness": 300, "damping": 10}"#, sprung(1.0, 300.0, 10.0, 1.390252)),
        (r#"{"stiffness": 300, "mass": 2}"#, sprung(2.0, 300.0, 48.990, 0.753905)),
        (r#"{"stiffness": 100, "damping": 60}"#, sprung(1.0, 100.0, 60.0, 0.923341)),
        (
            r#"{"stiffness": 300, "damping": 10, "springDuration": 0.5, "duration": 0.3}"#,
            timed(spring(1.0, 300.0, 10.0, 0.5), 0.3),
        ),
        (r#"{"duration": 0.3, "curve": "spring"}"#, timed(spring(1.0, 157.914, 25.133, 0.734772), 0.3)),
        (r#"{"curve": "bouncy", "delay": 0.2}"#, Curve { delay: 0.2, ..sprung(1.0, 157.914, 17.593, 0.823562) }),
        (r#"{"duration": 20}"#, timed(DEFAULT, 10.0)),
        ("\"CUBIC-BEZIER( 0.1 , 0.2,0.3, 0.4 )\"", timed(Shape::Bezier(0.1, 0.2, 0.3, 0.4), 0.25)),
        ("\"cubicbezier(0.1, 0.2, 0.3, 0.4)\"", timed(Shape::Bezier(0.1, 0.2, 0.3, 0.4), 0.25)),
        ("[0.1, 0.2, 0.3, 0.4]", timed(Shape::Bezier(0.1, 0.2, 0.3, 0.4), 0.25)),
        ("\"0.4\"", timed(DEFAULT, 0.4)),
    ];
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|(text, expected)| {
            let found = parse(text);
            (!found.is_some_and(|found| same(found, *expected))).then(|| format!("{text}: {found:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn no_animation() {
    for text in [
        "null",
        "0",
        "-1",
        "false",
        "\"nonsense\"",
        "[1, 2, 3]",
        r#"{"duration": 0}"#,
        r#"{"stiffness": 100, "springDuration": 0, "duration": 0.3}"#,
        "\"cubic-bezier(0.1, 0.2, 0.3)\"",
        "\"cubic-bezier(0.1, 0.2, 0.3, 0.4, 0.5)\"",
    ] {
        assert_eq!(parse(text), None, "{text}");
    }
    assert_eq!(Curve::parse(&Value::Double(f64::NAN)), None);
}

#[test]
fn beziers_follow_their_closed_form() {
    for (x1, y1, x2, y2) in [
        (0.25, 0.1, 0.25, 1.0),
        (0.42, 0.0, 1.0, 1.0),
        (0.0, 0.0, 0.58, 1.0),
        (0.42, 0.0, 0.58, 1.0),
        (0.3, 1.4, 0.6, 1.0),
        (1.0, -10.0, 0.5, 1.0),
        (0.5, 1.0 + 0.4 / 3.0, 1.0, 1.0),
    ] {
        let shape = Shape::Bezier(x1, y1, x2, y2);
        for step in 1..1000 {
            let t = f64::from(step) / 1000.0;
            let u = 1.0 - t;
            let x = 3.0 * u * u * t * x1 + 3.0 * u * t * t * x2 + t * t * t;
            let y = 3.0 * u * u * t * y1 + 3.0 * u * t * t * y2 + t * t * t;
            assert!(close(shape.at(x), y, 1e-6), "{shape:?} at {x}: {} for {y}", shape.at(x));
        }
    }
    assert_eq!(Shape::Linear.at(0.3), 0.3);
    assert_eq!(Shape::Hold.at(0.99), 0.0);
    for shape in [Shape::Linear, Shape::Hold, DEFAULT, spring(1.0, 300.0, 10.0, 0.5)] {
        assert_eq!((shape.at(-1.0), shape.at(f64::NAN), shape.at(1.0), shape.at(7.0)), (0.0, 0.0, 1.0, 1.0));
    }
}

fn solved(mass: f64, stiffness: f64, damping: f64, until: f64) -> Vec<(f64, f64)> {
    let accelerate = |x: f64, v: f64| (-stiffness * (x - 1.0) - damping * v) / mass;
    let step = 1e-5;
    let (mut x, mut v) = (0.0, 0.0);
    let mut out = Vec::new();
    for n in 0..(until / step).round() as usize {
        if n % 1000 == 0 {
            out.push((n as f64 * step, x));
        }
        let (k1x, k1v) = (v, accelerate(x, v));
        let (k2x, k2v) = (v + 0.5 * step * k1v, accelerate(x + 0.5 * step * k1x, v + 0.5 * step * k1v));
        let (k3x, k3v) = (v + 0.5 * step * k2v, accelerate(x + 0.5 * step * k2x, v + 0.5 * step * k2v));
        let (k4x, k4v) = (v + step * k3v, accelerate(x + step * k3x, v + step * k3v));
        x += step / 6.0 * (k1x + 2.0 * k2x + 2.0 * k3x + k4x);
        v += step / 6.0 * (k1v + 2.0 * k2v + 2.0 * k3v + k4v);
    }
    out
}

#[test]
fn springs_follow_their_equation() {
    for (mass, stiffness, damping) in [
        (1.0, 157.914, 2.0 * 157.914f64.sqrt()),
        (1.0, 157.914, 17.593),
        (1.0, 300.0, 10.0),
        (2.0, 300.0, 2.0 * 600f64.sqrt()),
        (1.0, 100.0, 0.0),
        (3.0, 1000.0, 109.0),
    ] {
        let shape = spring(mass, stiffness, damping, 2.0);
        for (t, x) in solved(mass, stiffness, damping, 2.0) {
            assert!(
                close(shape.at(t / 2.0), x, 1e-6),
                "{mass} {stiffness} {damping} at {t}: {} for {x}",
                shape.at(t / 2.0)
            );
        }
    }
}

#[test]
fn overdamped_springs_move_as_critical_ones() {
    let critical = 2.0 * (3.0f64 * 1000.0).sqrt();
    for t in 1..100 {
        let x = f64::from(t) / 100.0;
        assert_eq!(spring(3.0, 1000.0, 500.0, 0.6).at(x), spring(3.0, 1000.0, critical, 0.6).at(x));
    }
    assert_eq!(settling(3.0, 1000.0, 500.0), settling(3.0, 1000.0, critical));
}

#[test]
fn core_animation_plays_overdamped_springs_as_critical_ones() {
    let samples = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/motion/springs.txt")).unwrap();
    let mut count = 0;
    for line in samples.lines() {
        let (head, values) = line.split_once(':').unwrap();
        let head: Vec<f64> = head.split_whitespace().filter_map(|w| w.parse().ok()).collect();
        let shape = spring(head[0], head[1], head[2], 1.0);
        for (n, value) in values.split_whitespace().enumerate() {
            let t = n as f64 * 0.05;
            let value: f64 = value.parse().unwrap();
            assert!(close(shape.at(t).clamp(0.0, 1.0), value, 1.0 / 255.0), "{line}: {} at {t}", shape.at(t));
            count += 1;
        }
    }
    assert_eq!(count, 85);
}

#[test]
fn springs_settle_within_a_thousandth() {
    for ratio in [0.1, 0.3, 0.5, 0.7, 0.9, 0.95, 0.99, 0.999, 1.0, 1.5, 4.0] {
        let (mass, stiffness) = (1.0f64, 400.0f64);
        let damping = ratio * 2.0 * (stiffness * mass).sqrt();
        let settled = settling(mass, stiffness, damping);
        assert!(settled < 4.0, "{ratio}");
        let shape = spring(mass, stiffness, damping, 10.0);
        for n in 0..3000 {
            let t = settled + f64::from(n) * 0.001;
            assert!((1.0 - shape.at(t / 10.0)).abs() <= 1e-3 + 1e-12, "{ratio} at {t}: {}", shape.at(t / 10.0));
        }
    }
    assert_eq!(settling(1.0, 100.0, 0.0), 2.0);
    assert_eq!(settling(1.0, 0.01, 0.2), 4.0);
}
