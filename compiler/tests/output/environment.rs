use std::rc::Rc;

use loom_page::declared::TYPES;
use loom_page::look::{Surroundings, Theme, Wording};
use loom_page::{Record, Value, file};

use crate::shown::Shown;
use crate::written::{document, whole, why_not_whole};

fn surrounded(change: impl FnOnce(&mut Theme, &mut Surroundings)) -> Theme {
    let (mut theme, mut around) = (Theme::default(), Surroundings::default());
    change(&mut theme, &mut around);
    Theme { around: Some(Rc::new(around)), ..theme }
}

fn surround(page: &mut Shown, change: impl FnOnce(&mut Theme, &mut Surroundings)) {
    page.view.set_theme(surrounded(change));
    page.update();
}

type Change = fn(&mut Theme, &mut Surroundings);

const OWN: [(&str, &str, &str, Change); 6] = [
    ("dark", "false", "true", |theme, _| theme.dark = true),
    ("rightToLeft", "false", "true", |theme, _| theme.right_to_left = true),
    ("highContrast", "false", "true", |_, around| around.high_contrast = true),
    ("powerSaving", "false", "true", |_, around| around.power_saving = true),
    ("active", "false", "true", |_, around| around.active = true),
    ("textScale", "1", "1.5", |_, around| around.wording = Wording::new(1.5, "")),
];

#[test]
fn a_page_reads_each_value_of_the_engine_and_follows_it() {
    for (name, before, after, change) in OWN {
        let mut page = whole(&format!("component Main {{ Text(\"\\(env.{name})\") }}"));
        page.place_of(before);
        surround(&mut page, change);
        page.place_of(after);
        surround(&mut page, |_, _| {});
        page.place_of(before);
    }
}

#[test]
fn a_first_value_reads_each_value_of_the_engine_once() {
    for (name, before, after, change) in OWN {
        let page =
            document(&format!("component Main {{ state was = once(env.{name}) Text(\"\\(was) \\(env.{name})\") }}"));
        let mut page = Shown::surrounded(page, &[], surrounded(change));
        page.place_of(&format!("{after} {after}"));
        surround(&mut page, |_, _| {});
        page.place_of(&format!("{after} {before}"));
    }
}

#[test]
fn a_page_reads_the_pixels_in_a_point() {
    let mut page =
        whole("component Main { state was = once(env.scale) state n = 0 Text(\"\\(was) \\(env.scale) \\(n)\") }");
    page.place_of("1 1 0");
    page.view.resize(400.0, 600.0, 1.5);
    page.update();
    page.place_of("1 1.5 0");
    page.set("n", Value::Int(4));
    page.place_of("1 1.5 4");
}

#[test]
fn a_page_keeps_only_the_values_that_it_reads() {
    let kept = |body: &str| {
        let page = document(&format!("component Main {{ {body} }}"));
        page.state.iter().map(|slot| slot.name.to_string()).collect::<Vec<_>>()
    };
    assert_eq!(kept("Text(\"a\")"), [""; 0]);
    let twice = "VStack { Text(env.dark ? \"a\" : \"b\") Text(\"\\(env.dark) \\(env.textScale)\") }";
    assert_eq!(kept(twice), ["env.dark", "env.textScale"]);
}

fn given(values: &[(&str, Value)]) -> Vec<(Box<str>, Value)> {
    values.iter().map(|(name, value)| ((*name).into(), value.clone())).collect()
}

fn give(page: &mut Shown, values: &[(&str, Value)]) {
    surround(page, |_, around| around.values = given(values));
}

const GAPS: &str = "
    environment gap: number = 3 * 4
    environment name: string? = nil
    environment steps: [int] = [1, 2]
    environment tint: color = .accent
";

#[test]
fn a_page_reads_the_app_s_values_and_their_defaults() {
    let page = "component Main {
        state was = once(env.gap)
        Text(\"\\(env.gap) \\(env.name ?? \"none\") \\(env.steps.sum()) \\(was)\").foreground(env.tint)
    }";
    let mut page = whole(&format!("{GAPS}{page}"));
    page.place_of("12 none 3 12");
    give(&mut page, &[("gap", Value::Double(2.5)), ("other", Value::Int(1))]);
    page.place_of("2.5 none 3 12");
    give(&mut page, &[("name", Value::string("Tea")), ("steps", Value::list(vec![Value::Int(7)]))]);
    page.place_of("12 Tea 7 12");
    give(&mut page, &[]);
    page.place_of("12 none 3 12");
}

#[test]
fn a_page_keeps_only_the_declared_values_that_it_reads() {
    let page = document(&format!("{GAPS}component Main {{ Text(\"\\(env.gap + env.gap)\") }}"));
    let kept: Vec<_> = page.state.iter().map(|slot| (slot.name.to_string(), slot.initial.clone())).collect();
    assert_eq!(kept, [("env.gap".to_owned(), Value::Int(12))]);
}

#[test]
fn a_default_that_is_not_known_before_the_page_opens_is_refused() {
    for (default, text) in [
        ("number = [1][4]", "Text(\"\\(env.gap)\")"),
        ("px = 2px", "Text(\"a\").padding(env.gap)"),
        ("string = format.number(2)", "Text(env.gap)"),
    ] {
        let page = format!("environment gap: {default} component Main {{ {text} }}");
        let why = why_not_whole(&page);
        assert!(why.contains("The default of `env.gap` isn't known before the page opens"), "{default}: {why}");
    }
}

#[test]
fn a_function_a_constant_and_a_component_read_the_environment() {
    let page = "
        environment gap: number = 4
        let twice = env.gap * 2
        func wider(by: number) -> number = twice + by
        component Inner(size: number = env.gap) { Text(\"inner \\(size) \\(wider(size))\") }
        component Main { VStack { Inner() Inner(1).onTap { save(wider(1)) } } }";
    let mut page = whole(page);
    page.place_of("inner 4 12");
    give(&mut page, &[("gap", Value::Int(10))]);
    page.place_of("inner 10 30");
    page.click("inner 1 21");
    assert_eq!(page.did(), "save[Double(21.0)]\n");
}

const GAP: &str = "environment gap: number = 4 environment name: string = \"none\"
    component Read(of: string) { Text(\"\\(of) \\(env.gap) \\(env.name)\") }
    component Box { VStack { content } }
    component Wide { VStack { content }.environment(gap: 9) }
    component Row { HStack { slot icon(2) { Text(\"bare \\(env.gap)\") } content }.environment(gap: 30) }
    let half = env.gap / 2
    func told(n: number) -> string = \"told \\(env.gap + n) \\(half)\"
    ";

fn shows(body: &str, wanted: &[&str]) {
    let page = whole(&format!("{GAP}component Main {{ {body} }}"));
    assert_eq!(page.texts(), wanted, "{body}");
}

#[test]
fn a_view_sets_the_environment_of_what_is_inside_it() {
    shows("VStack { Read(\"a\") Read(\"b\").environment(gap: 5) Read(\"c\") }", &["a 4 none", "b 5 none", "c 4 none"]);
    shows(
        "VStack { VStack { Text(\"\\(env.gap)\") Read(\"a\") }.environment(gap: env.gap + 1, name: \"x\").padding(env.gap) }",
        &["5", "a 5 x"],
    );
    shows(
        "VStack { VStack { Read(\"a\") VStack { Read(\"b\") }.environment(gap: env.gap * 2) }.environment(gap: 5) }",
        &["a 5 none", "b 10 none"],
    );
    shows(
        "VStack { if env.gap == 4 { Read(\"a\") } for i in [1, 2] key i { Read(\"\\(i)\").environment(gap: i) } }
            .environment(name: \"in\")",
        &["a 4 in", "1 1 in", "2 2 in"],
    );
}

#[test]
fn what_a_component_is_given_reads_what_is_around_its_place() {
    shows("Box { Read(\"a\") Text(\"\\(env.gap)\") }.environment(gap: 5)", &["a 5 none", "5"]);
    shows("Wide { Read(\"a\") Text(\"\\(env.gap)\") }", &["a 9 none", "9"]);
    shows("Wide { Box { Wide { Read(\"a\") }.environment(gap: 1) Read(\"b\") } }", &["a 9 none", "b 9 none"]);
    shows("Row { Read(\"a\") }", &["bare 30", "a 30 none"]);
    shows(
        "Row { icon: { n => Text(\"\\(n) \\(env.gap)\") Read(\"i\") } Read(\"a\") }",
        &["2 30", "i 30 none", "a 30 none"],
    );
}

#[test]
fn a_function_and_a_constant_read_what_is_around_the_place_that_uses_them() {
    shows(
        "let own = told(1) VStack { Text(own) Text(told(2)) Text(\"\\(half)\") }.environment(gap: 10)",
        &["told 5 2", "told 12 5", "5"],
    );
    shows(
        "func mine() -> string = told(3) VStack { Text(mine()) Text([1, 2].map(n => told(n)).join(\", \")) }
            .environment(gap: 20)",
        &["told 7 2", "told 21 10, told 22 10"],
    );
}

#[test]
fn an_action_reads_what_is_around_its_view() {
    let page = format!(
        "{GAP}func keep(n: number) {{ save(n + env.gap) }}
        component Tap {{ Text(\"tap\").onTap {{ save(env.gap); keep(100) }} }}
        component Main {{
            state wide = 7
            VStack {{ Text(\"wider\").onTap {{ wide += 1; save(env.gap) }} Tap() }}.environment(gap: wide)
        }}"
    );
    let mut page = whole(&page);
    page.click("tap");
    assert_eq!(page.did(), "save[Int(7)]\nsave[Double(107.0)]\n");
    page.click("wider");
    page.click("tap");
    assert!(page.did().ends_with("save[Int(8)]\nsave[Double(108.0)]\n"), "{}", page.did());
}

#[test]
fn a_value_that_is_set_follows_its_state_and_the_app() {
    let body = "state wide = false VStack { Read(\"a\").onTap { wide = !wide } }.environment(gap: wide ? 40 : env.gap)";
    let mut page = whole(&format!("{GAP}component Main {{ {body} }}"));
    page.click("a 4 none");
    page.place_of("a 40 none");
    page.click("a 40 none");
    give(&mut page, &[("gap", Value::Int(6)), ("name", Value::string("app"))]);
    page.place_of("a 6 app");
}

#[test]
fn enabled_is_false_inside_what_is_disabled() {
    let on = "component On(of: string) { Text(env.enabled ? \"\\(of) on\" : \"\\(of) off\") }";
    let read = |body: &str| whole(&format!("{on} component Main {{ {body} }}")).texts();
    assert_eq!(read("VStack { On(\"a\") Text(\"\\(env.enabled)\") }"), ["a on", "true"]);
    assert_eq!(read("VStack { On(\"a\").disabled() On(\"b\").disabled(false) }"), ["a off", "b on"]);
    let nested = "VStack { VStack { On(\"a\") }.disabled(false) VStack { On(\"b\") } }.disabled(env.enabled)";
    assert_eq!(read(nested), ["a off", "b off"]);
    let body =
        "state busy = false VStack { Text(\"turn\").onTap { busy = !busy } HStack { On(\"a\") }.disabled(busy) }";
    let mut page = whole(&format!("{on} component Main {{ {body} }}"));
    page.place_of("a on");
    page.click("turn");
    page.place_of("a off");
}

#[test]
fn a_page_that_sets_a_value_that_nobody_reads_is_the_page_without_it() {
    let page = |set: &str| {
        let read = "component Inner { slot icon Text(\"b\") content }";
        let body = format!("VStack {{ Inner {{ icon: {{ Text(\"i\") }} Text(\"c\") }}{set} }}{set}");
        document(&format!("environment gap: number = 4 {read} component Main {{ {body} }}"))
    };
    assert_eq!(format!("{:?}", page(".environment(gap: 5)")), format!("{:?}", page("")));
}

#[test]
fn the_blocks_of_every_kind_take_a_value() {
    for body in [
        "Text { Span(\"\\(env.gap) \\(env.gap)\") }.environment(gap: wide + 1)",
        "List { for i in [1] key i { Text(\"\\(env.gap) \\(env.gap)\") } }.environment(gap: wide + 1).frame(height: 90)",
        "ScrollView { Text(\"\\(env.gap) \\(env.gap)\") }.environment(gap: wide + 1).frame(height: 90)",
        "Button { Text(\"\\(env.gap) \\(env.gap)\") }.environment(gap: wide + 1)",
        "Pager($page) { for i in [1] key i { Text(\"\\(env.gap) \\(env.gap)\") } }.environment(gap: wide + 1).frame(height: 90)",
    ] {
        let page = whole(&format!("{GAP}component Main {{ state wide = 6 state page = 1 {body} }}"));
        assert_eq!(page.texts(), ["7 7"], "{body}");
    }
    for option in ["Option(1) { Text(\"\\(env.gap)\") }.environment(gap: 5)", "Option(1) { Text(\"\\(env.gap)\") }"] {
        let body = format!("state picked = 1 Segments($picked) {{ {option} }}.environment(gap: 6)");
        document(&format!("{GAP}component Main {{ {body} }}"));
    }
}

#[test]
fn what_stands_outside_of_an_if_inside_a_set_value_stays() {
    let page = "
        environment gap: number = 4
        component Part { VStack { if env.gap > 5 { Text(\"wide\") } Text(\"part\").transition(.fade) } }
        component Main {
            state gap = 1
            VStack { Text(\"turn\").onTap { gap = 10 - gap } VStack { Part() }.environment(gap: gap) }
        }";
    let mut page = whole(page);
    let part = |page: &Shown| page.ids_of("part");
    let first = part(&page);
    for words in [vec!["turn", "wide", "part"], vec!["turn", "part"]] {
        page.click("turn");
        assert_eq!(page.texts(), words);
        assert_eq!(part(&page), first);
    }
}

#[test]
fn what_an_action_keeps_stays_as_it_was_after_a_wait() {
    let late = "async func late(n: number) -> number { await sleep(1); return n }";
    for action in [
        "let x = env.gap; await sleep(1); kept = x",
        "let x = env.gap; after(1) { kept = x }",
        "kept = await late(env.gap)",
    ] {
        for around in ["", ".environment(gap: env.gap)"] {
            let part = format!(
                "component Part(gap: number, $kept: number) {{ VStack {{ Text(\"go\").onTap {{ {action} }} Text(\"\\(kept)\") }} }}"
            );
            let main = format!("component Main {{ state kept = 0.0 VStack {{ Part(env.gap, $kept) }}{around} }}");
            let given = action.replace("env.gap", "gap");
            for part in [part.clone(), part.replace(action, &given)] {
                let mut page = whole(&format!("{GAP}{late} {part} {main}"));
                page.click("go");
                surround(&mut page, |_, around| around.values = vec![("gap".into(), Value::Double(8.0))]);
                page.wait(1.5);
                assert_eq!(page.texts(), ["go", "4"], "{part} {main}");
            }
        }
    }
}

#[test]
fn a_modifier_of_the_app_takes_its_defaults_from_around_the_view() {
    let declared = "let third = env.gap / 3 func twice(n: number) -> number = env.gap * n \
         extern modifier glow(size: number = third + twice(2), more: number = env.gap)";
    let page = |set: &str| {
        let body = format!("VStack {{ Text(\"\\(env.gap)\").glow(){set} }}.environment(gap: 10)");
        format!("{:?}", document(&format!("{GAP}{declared} component Main {{ {body} }}")))
    };
    let written = format!(
        "{:?}",
        document(&format!(
            "{GAP}{declared} component Main {{ VStack {{ Text(\"\\(env.gap)\").glow(third + twice(2), env.gap) }}.environment(gap: 10) }}"
        ))
    );
    assert_eq!(page(""), written);
    assert!(!written.contains("env.gap"), "{written}");
}

fn case(of: &str, name: &str, holds: Value) -> Value {
    let fields = [("$enum", Value::string(of)), ("$case", Value::string(name)), ("$payload", holds)];
    record(&fields)
}

fn record(fields: &[(&str, Value)]) -> Value {
    Value::Record(Record::from_pairs(fields.iter().map(|(name, value)| (Rc::from(*name), value.clone()))))
}

fn why_not(declared: &str, value: Value) -> Option<String> {
    let types = "type Tea { name: string, cups: int?, milk: Tea? = nil } enum Kind { plain, cups(int), of(Tea) }";
    let compiled = document(&format!(
        "{types} environment it: {declared} component Main {{ state kept = once(env.it) Text(\"tea\") }}"
    ));
    let compiled = file::read(&file::write(&compiled)).unwrap();
    surrounded(|_, around| around.values = vec![("it".into(), value)]).misfit(&compiled)
}

#[test]
fn the_app_s_value_is_compared_with_the_declared_type() {
    let tea = |cups: Value| record(&[("name", Value::string("green")), ("cups", cups)]);
    let list = |items: &[Value]| Value::list(items.to_vec());
    let whole = Value::Int(3);
    for (declared, value) in [
        ("number? = 4", Value::Null),
        ("number? = 4", Value::Double(2.5)),
        ("number = 4", whole.clone()),
        ("int = 4", whole.clone()),
        ("int = 4", Value::Double(3.0)),
        ("[int] = []", list(&[whole.clone(), Value::Double(3.0)])),
        ("[int?] = []", list(&[whole.clone(), Value::Null])),
        ("[string: int] = [:]", record(&[("a", whole.clone())])),
        ("Kind = .plain", case("Kind", "cups", whole.clone())),
        ("Kind = .cups(2)", Value::string("plain")),
        ("Kind? = .cups(2)", Value::Null),
        ("Kind = .plain", case("Kind", "of", tea(Value::Null))),
        ("Tea? = nil", tea(whole.clone())),
        ("Tea? = nil", record(&[("name", Value::string("green"))])),
        ("Tea? = nil", record(&[("name", Value::string("green")), ("milk", tea(whole.clone()))])),
        ("date? = nil", Value::Double(1.5)),
        ("Edge = .top", Value::string("bottom")),
        ("paint = .black", record(&[("type", Value::string("linear"))])),
        ("paint = .linear([.white, .black])", Value::string("accent")),
        ("curve = .ease(0.3)", record(&[("curve", Value::string("linear")), ("duration", Value::Double(0.2))])),
        ("curve = .linear(0.3)", Value::Double(0.3)),
        ("Digits = .natural", Value::string("digits")),
        ("Digits = .equal", Value::Bool(false)),
    ] {
        assert_eq!(why_not(declared, value.clone()), None, "{declared} {value:?}");
    }
    let half = Value::Double(2.5);
    let words = Value::string("tea");
    for (declared, value, given, name, wanted) in [
        ("int = 4", half.clone(), "2.5", "it", "a whole number"),
        ("int = 4", words.clone(), "a string", "it", "a whole number"),
        ("number? = nil", words.clone(), "a string", "it", "a number"),
        ("number = 4", Value::Null, "none", "it", "a number"),
        ("[int] = []", list(&[whole.clone(), words.clone()]), "a string", "it[1]", "a whole number"),
        ("[int] = []", whole.clone(), "a number", "it", "a list"),
        ("[string: int] = [:]", record(&[("a", half.clone())]), "2.5", "it[\"a\"]", "a whole number"),
        ("Kind = .plain", words.clone(), "`tea`", "it", "a case of `Kind`"),
        ("Kind = .plain", Value::string("cups"), "`cups` without its value", "it", "a case of `Kind`"),
        ("Kind = .plain", case("Kind", "plain", whole.clone()), "`plain` with a value", "it", "a case of `Kind`"),
        ("Kind = .plain", case("Kind", "cups", half.clone()), "2.5", "it.cups", "a whole number"),
        ("Kind = .plain", case("Other", "cups", whole.clone()), "a record", "it", "a case of `Kind`"),
        ("Tea? = nil", tea(half.clone()), "2.5", "it.cups", "a whole number"),
        ("Tea? = nil", record(&[("cups", whole.clone())]), "none", "it.name", "a string"),
        ("Edge = .top", whole.clone(), "a number", "it", "a string"),
        ("Edge? = nil", whole.clone(), "a number", "it", "a string"),
        ("[Edge] = []", Value::list(vec![whole.clone()]), "a number", "it[0]", "a string"),
        ("paint = .black", whole.clone(), "a number", "it", "a color or a gradient"),
        ("curve = .ease(0.3)", words.clone(), "a string", "it", "a curve"),
        ("Digits = .equal", whole.clone(), "a number", "it", "a kind of digits"),
    ] {
        let said = format!("the environment gives {given} for `{name}`, which is {wanted} in the page");
        assert_eq!(why_not(declared, value), Some(said), "{declared}");
    }
}

#[test]
fn only_a_page_that_reads_a_declared_value_has_its_type() {
    let types = |page: &str| document(page).meta.get(TYPES).is_some();
    assert!(types("environment gap: number = 4 component Main { Text(\"\\(env.gap)\") }"));
    assert!(!types("environment gap: number = 4 component Main { Text(\"\\(env.dark)\") }"));
}

#[test]
fn a_view_turned_on_from_outside_reads_that_it_is_on() {
    let on = "component On { Text(env.enabled ? \"on\" : \"off\") }";
    let page = |parts: &str, body: &str| {
        let main = format!("component Main {{ state no = false state yes = true {body} }}");
        whole(&format!("{on} {parts} {main}")).texts()
    };
    let part = "component Part(busy: bool = true) { VStack { On() }.disabled(busy) }";
    assert_eq!(page(part, "VStack { Part() Part().disabled(false) Part().disabled(no) }"), ["off", "on", "on"]);
    assert_eq!(page(part, "VStack { Part(false) Part(false).disabled(yes) }"), ["on", "off"]);
    assert_eq!(page(part, "VStack { Part().disabled(false) Part(false) }.disabled()"), ["off", "off"]);
    let through = format!("{part} component Through {{ Part() }} component Own {{ Part(false).disabled() }}");
    assert_eq!(page(&through, "VStack { Through() Through().disabled(false) }"), ["off", "on"]);
    assert_eq!(page(&through, "VStack { Own() Own().disabled(false) }"), ["off", "on"]);
    let deeper = "component Part { VStack { HStack { On() }.disabled() On() }.disabled() }";
    assert_eq!(page(deeper, "Part().disabled(false)"), ["off", "on"]);
    let either =
        "component Part(wide: bool) { if wide { VStack { On() }.disabled() } else { HStack { On() }.disabled() } }";
    assert_eq!(
        page(either, "VStack { Part(true).disabled(false) Part(false).disabled(no) Part(false) }"),
        ["on", "on", "off"]
    );
    let slotted = "component Part { VStack { content }.disabled() }";
    assert_eq!(page(slotted, "VStack { Part { On() } Part { On() }.disabled(false) }"), ["off", "on"]);
}

#[test]
fn an_async_function_keeps_the_value_that_it_was_called_with() {
    let mut page = whole(
        "
        environment gap: number = 4
        async func late() -> string { let first = env.gap; await sleep(1); return \"\\(first) \\(env.gap)\" }
        component Part($told: string) {
            func own() -> string = \"\\(env.gap)\"
            Text(\"go\").onTap { let first = env.gap; let of = await late(); told = \"\\(of), \\(first) \\(env.gap) \\(own())\" }
        }
        component Main {
            state told = \"\"
            state wide = 7
            VStack {
                VStack { Part($told) }.environment(gap: wide)
                Text(\"wider\").onTap { wide = 9 }
                Text(told)
            }
        }",
    );
    page.click("go");
    page.click("wider");
    page.wait(1.5);
    assert_eq!(page.texts(), ["go", "wider", "7 7, 7 9 9"]);
}

#[test]
fn an_async_function_reads_anew_what_only_the_app_sets() {
    let mut page = whole(
        "
        environment gap: number = 4
        environment name: string = \"a\"
        async func late() -> string { let first = env.gap; await sleep(1); return \"\\(first) \\(env.gap) \\(env.name)\" }
        component Part($told: string) { Text(\"go\").onTap { told = await late() } }
        component Main { state told = \"\" VStack { VStack { Part($told) }.environment(name: \"b\") Text(told) } }",
    );
    page.click("go");
    surround(&mut page, |_, around| around.values = vec![("gap".into(), Value::Int(8))]);
    page.wait(1.5);
    assert_eq!(page.texts(), ["go", "4 8 b"]);
}
