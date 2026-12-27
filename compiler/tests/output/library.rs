use loom_page::look::Theme;
use loom_page::view::DIRECTION_SLOT;
use loom_page::{Document, Value};

use crate::brief::brief;
use crate::kept::Kept;
use crate::shown::Shown;
use crate::written;
use crate::written::{document, shown, state, whole, why_not};

#[test]
fn functions_of_text_are_the_old_ones() {
    let mut kept = Kept::of("functions_of_text_are_the_old_ones");
    kept.same_lines(&[
        "words.count()",
        "words.isEmpty()",
        "words.contains(\"at\")",
        "words.startsWith(\"Ca\")",
        "words.endsWith(\"x\")",
        "words.indexOf(\"t\")",
        "words.indexOf(\"t\", from: 3)",
        "words.substring(1)",
        "words.substring(1, to: 3)",
        "words.split(\"t\").join(\"-\")",
        "words.replace(\"t\", \"p\")",
        "\" x \".trim()",
        "words.upper() + words.lower()",
        "words.padStart(6) + words.padEnd(8, \".\")",
        "words.reverse()",
        "words.utf16()",
        "text.digits(words)",
        "text.number(\"1,2\") ?? 0",
        "int(\"12\") ?? 0",
        "number(\"1.5\") ?? 0",
        "l10n(\"Hello\")",
        "l10n(\"Hello\", words, n)",
        "l10n(\"Members\", count: n)",
    ]);
}

#[test]
fn functions_of_numbers_are_the_old_ones() {
    let mut kept = Kept::of("functions_of_numbers_are_the_old_ones");
    kept.same_lines(&[
        "abs(0 - n)",
        "round(part) + floor(part) + ceil(part)",
        "min(n, 5) + max(n, 5, 7)",
        "(all.min() ?? 0) + (all.max() ?? 0)",
        "clamp(n, 2, 4)",
        "part.fixed(3)",
        "sin(part) + cos(part) + tan(part)",
        "atan2(part, 1) + sqrt(part) + pow(part, 3)",
        "random(7) + random(7, 10)",
    ]);
}

#[test]
fn functions_of_lists_are_the_old_ones() {
    let mut kept = Kept::of("functions_of_lists_are_the_old_ones");
    kept.same_lines(&[
        "all.count() + (all.first() ?? 0) + (all.last() ?? 0)",
        "all.at(1) ?? 0",
        "all.at(9) ?? 0",
        "all.contains(5)",
        "all.indexOf(8)",
        "all.slice(1).count() + all.slice(0, to: 2).count()",
        "range(4).sum() + range(2, 5).sum()",
        "all.reverse().sort().first() ?? 0",
        "[3, 3, 4].unique().count()",
        "zip(all, all).count() + all.chunk(2).count()",
        "all.map((x) => x * 2).sum()",
        "all.filter((x) => x > 3).count()",
        "all.any((x) => x > 7)",
        "all.all((x) => x > 7)",
        "all.find((x) => x > 3) ?? 0",
        "all.findIndex((x) => x > 3)",
        "all.count((x) => x > 3)",
        "all.sum((x) => x * n)",
        "all.sortBy((x) => 0 - x).first() ?? 0",
        "all.minBy((x) => 0 - x) ?? 0",
        "all.maxBy((x) => 0 - x) ?? 0",
        "all.reduce(1, (sum, x) => sum * x)",
        "all.groupBy((x) => x > 3 ? \"a\" : \"b\").keys().join()",
    ]);
}

#[test]
fn the_app_s_language_writes_numbers() {
    let mut kept = Kept::of("the_app_s_language_writes_numbers");
    kept.same_lines(&[
        "format.number(part)",
        "format.number(part, digits: 1)",
        "format.percent(part)",
        "format.currency(n, \"EUR\")",
        "format.duration(part)",
        "format.duration(part, .units)",
        "format.duration(part, .clock)",
        "format.fileSize(n)",
    ]);
}

pub fn shown_each(document: Document, wait: f64, times: usize) -> String {
    let mut page = Shown::open(document, &[]);
    let shown = (0..times).map(|_| {
        let shown = format!("at {}\n{}", page.now, brief(&page));
        page.wait(wait);
        shown
    });
    shown.collect()
}

#[test]
fn the_app_s_language_writes_dates() {
    let new = |line: &str| {
        format!("component Main {{ state now = time.now() from time.now(every: 60) Text(\"\\({line})\") }}")
    };
    let mut kept = Kept::of("the_app_s_language_writes_dates");
    for line in [
        "format.date(now)",
        "format.date(now, .long)",
        "format.date(now, .short)",
        "format.date(now, .medium)",
        "format.date(now, .time)",
        "format.date(now, .dateTime)",
        "format.date(now, .relative)",
        "time.parts(now).offset",
        "format.relativeDate(now, now)",
        "time.seconds(now)",
        "time.parts(now, utc: true).hour",
        "time.parts(now).minute",
    ] {
        kept.same(line, &shown_each(document(&new(line)), 60.0, 2));
    }
}

#[test]
fn functions_that_the_engine_does_not_have_are_put_together() {
    let page = shown(
        "Text(\"\\(mix(2, 4, part))\") Text(\"\\(isFinite(part))\") Text(\"\\(isFinite(sqrt(part) / 0))\")
         Text([\"a\": 3, \"b\": 5].values().map((x) => \"\\(x)\").join())",
    );
    for text in ["2.5", "true", "false", "3, 5"] {
        page.place_of(text);
    }
}

#[test]
fn functions_that_need_the_engine_are_refused() {
    for (body, name) in [
        ("Text(\"\\(log(part))\")", "log"),
        ("Text(format.compact(part))", "format.compact"),
        ("Rectangle().fill(mix(.accent, .text, part))", "mix"),
    ] {
        assert!(why_not(body).contains(name), "{}", why_not(body));
    }
}

#[test]
fn sources_of_time_go_on_as_before() {
    let mut kept = Kept::of("sources_of_time_go_on_as_before");
    for source in [
        "time.now() from time.now(every: 0.5)",
        "time.now() from time.now(running: false)",
        "0 from time.tick(every: 0.25)",
        "0 from time.tick(every: 0.25, limit: 3)",
        "0 from time.tick(every: 0.25, running: false)",
        "0 from time.tick(every: 0.25, limit: 9, restart: 2)",
    ] {
        let line = if source.starts_with("time") { "time.seconds(t)" } else { "t" };
        let new = format!("component Main {{ state t = {source} Text(\"\\({line})\") }}");
        kept.same(source, &shown_each(document(&new), 0.3, 6));
    }
}

#[test]
fn a_frame_is_in_seconds() {
    let mut page = whole("component Main { state t = 0.0 from time.frame() Text(t >= 0.5 ? \"late\" : \"early\") }");
    page.place_of("early");
    (0..40).for_each(|_| page.wait(0.02));
    page.place_of("late");
    let still = "component Main { state t = 0.0 from time.frame(rate: 30, restart: 1, running: false) Text(t > 0 ? \"late\" : \"early\") }";
    let mut page = whole(still);
    (0..40).for_each(|_| page.wait(0.02));
    page.place_of("early");
}

#[test]
fn the_moment_alone_stays_as_it_was() {
    let mut page = whole("component Main { state opened = time.now() Text(\"\\(time.seconds(opened))\") }");
    page.place_of("10");
    page.wait(5.0);
    page.place_of("10");
}

#[test]
fn reduced_motion_is_read_from_the_app() {
    let page = shown("Text(env.reducedMotion ? \"still\" : \"moves\")");
    page.place_of("moves");
    assert_eq!(state(&page, "#reducedMotion"), Value::Bool(false));
}

#[test]
fn a_page_reads_the_direction_that_the_app_gives() {
    let source = "Text(env.rightToLeft ? \"left\" : \"right\")";
    let mut page = shown(source);
    page.place_of("right");
    page.view.set_theme(Theme { right_to_left: true, ..Theme::default() });
    page.update();
    page.place_of("left");
    Shown::laid_out(written::page(source), &[], true).place_of("left");
}

#[test]
fn only_a_page_that_reads_the_direction_keeps_it() {
    let kept = |page: &Shown| page.view.document().state.iter().filter(|s| &*s.name == DIRECTION_SLOT).count();
    assert_eq!(kept(&shown("Text(words)")), 0);
    let twice = "VStack { Text(env.rightToLeft ? \"a\" : \"b\") Text(\"\\(env.rightToLeft)\") }";
    assert_eq!(kept(&shown(twice)), 1);
}

#[test]
fn a_first_value_reads_the_direction() {
    let source = "component Main { state was = once(env.rightToLeft) Text(\"\\(was) \\(env.rightToLeft)\") }";
    let mut page = Shown::laid_out(written::document(source), &[], true);
    page.place_of("true true");
    page.view.set_theme(Theme::default());
    page.update();
    page.place_of("true false");
}

#[test]
fn a_dictionary_is_counted_and_searched() {
    let told = whole(
        "component Main {
            state all: [string: int] = [\"a\": 1, \"b\": 2]
            state none: [string: int] = [:]
            Text(\"\\(all.count()) \\(all.isEmpty()) \\(none.isEmpty()) \\(all.contains(\"b\")) \\(all.contains(\"c\"))\")
        }",
    );
    assert!(told.told().contains("2 false true true false"), "{}", told.told());
}
