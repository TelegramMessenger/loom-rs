use crate::kept::Kept;
use crate::written::why_not;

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
