use loom_page::{Record, Value};

use crate::kept::Kept;
use crate::shown::Shown;
use crate::told::told;
use crate::written::{document, why_not};

#[test]
fn a_text_has_spans() {
    let mut kept = Kept::of("a_text_has_spans");
    kept.same_drawings(&[
        "Text { Span(\"Rain \").bold() Span(words).foreground(.warning) Span(\" Share\").underline().link(\"share\") }",
        "Text { Span(words) Span(image: \"cat\") }",
        "Text(spans: [Span(text: \"\", image: \"cat\")])",
        "Text { Span(words).font(size: 20, weight: .thin, italic: true) Span(\"x\").strikethrough().spoiler() Span(\"y\").font(design: .monospaced) }",
        "Text { for one in all { Span(\"\\(one)\") } if on { Span(\"no\") } else { Span(\"yes\").italic() } }",
        "Text(spans: [Span(text: words, size: 72, weight: .thin), Span(text: \"°\", size: 40, foreground: #ffffffaa, bold: true)])",
    ]);
}

#[test]
fn a_look_that_the_engine_has_not_for_a_span_is_refused() {
    for (body, what) in [
        ("Text { Span(words).font(design: .serif) }", "design in a span"),
        ("Text { Span(words).font(digits: .equal) }", ".font(digits:) of a span"),
    ] {
        let message = why_not(body);
        assert!(message.contains(what), "{message}");
    }
}

#[test]
fn the_app_s_spans_reach_the_text_as_they_are() {
    let told = told(&document("component Main(parts: [Span]) { Text(spans: parts) }"));
    assert!(told.contains("Spans Slot(0)\n"), "{told}");
}

#[test]
fn a_span_of_the_app_looks_like_a_written_one() {
    let shown = |parts: Value| {
        Shown::open(document("component Main(parts: [Span]) { Text(spans: parts) }"), &[("parts", parts)]).told()
    };
    let written = |span: &str| Shown::open(document(&format!("component Main {{ Text {{ {span} }} }}")), &[]).told();
    let yes = Value::Bool(true);
    for (name, value, span) in [
        ("bold", yes.clone(), "Span(\"a\").bold()"),
        ("weight", Value::Int(300), "Span(\"a\").font(weight: .light)"),
        ("italic", yes.clone(), "Span(\"a\").italic()"),
        ("design", Value::string("monospaced"), "Span(\"a\").font(design: .monospaced)"),
        ("design", Value::string("rounded"), "Span(\"a\").font(design: .rounded)"),
        ("foreground", Value::string("#ff0000"), "Span(\"a\").foreground(#ff0000)"),
        ("underline", yes.clone(), "Span(\"a\").underline()"),
        ("strikethrough", yes.clone(), "Span(\"a\").strikethrough()"),
        ("spoiler", yes, "Span(\"a\").spoiler()"),
        ("size", Value::Int(20), "Span(\"a\").font(size: 20)"),
        ("link", Value::string("a.b"), "Span(\"a\").link(\"a.b\")"),
    ] {
        let fields = [("text", Value::string("a")), (name, value)].map(|(name, value)| (name.into(), value));
        let app_s = shown(Value::list(vec![Value::Record(Record::from_pairs(fields))]));
        assert_eq!(app_s, written(span), "{name}");
        assert_ne!(app_s, written("Span(\"a\")"), "{name}");
    }
}

#[test]
fn a_span_that_doesnt_say_takes_the_text_s_italic() {
    let part = Value::Record(Record::from_pairs([("text".into(), Value::string("a"))]));
    let app_s = "component Main(parts: [Span]) { Text(spans: parts).italic() }";
    let app_s = Shown::open(document(app_s), &[("parts", Value::list(vec![part]))]).told();
    assert_eq!(app_s, Shown::open(document("component Main { Text { Span(\"a\") }.italic() }"), &[]).told());
    assert_ne!(app_s, Shown::open(document("component Main { Text { Span(\"a\") } }"), &[]).told());
}
