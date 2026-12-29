use std::cmp::Ordering::{self, Equal};

use loom_page::{Document, NodeKind, PropKey, Value};

use crate::kept::Kept;
use crate::shown::Shown;
use crate::told::difference;
use crate::written::{document, whole};

const LIST: &str = "List { for n in range(100) key n { Text(\"r\\(n)\") } }";
const FADES: u32 = 6;
const SLIDES: u32 = 7;
const ROWS: &str = "for n in range(100) key n { Text(\"r\\(n)\") }";
const SIZES: [(f64, f64); 6] = [
    (400.0, 600.0),
    (90.0, 45.0),
    (1500.0, 2500.0),
    (400.0, f64::INFINITY),
    (f64::INFINITY, 600.0),
    (f64::INFINITY, f64::INFINITY),
];

fn single_views() -> Vec<String> {
    let mut views: Vec<String> = [
        "Text(\"a\")",
        "Text(\"a\").frame(width: 50, height: 30)",
        "Text(\"a\").background(.card)",
        "Text(\"a\").fillWidth()",
        "Text(\"a\").grow()",
        "Text(\"a\").grow(0)",
        "Text(\"a\").frame(maxWidth: 60, maxHeight: 40)",
        "Text(\"a\").frame(minWidth: 900, minHeight: 900)",
        "Text(\"a\").frame(width: env.rightToLeft ? 50 : 60, height: 900).padding(5)",
        "Text(\"a\").aspect(2)",
        "Text(\"a\").priority(2)",
        "Text(\"a\").margin(7)",
        "Text(\"a\").margin(h: 5, v: 6)",
        "Text(\"a\").margin(top: 1, bottom: 2, leading: 3, trailing: 4)",
        "Text(\"a\").alignSelf(.trailing)",
        "Text(\"a\").alignSelf(env.rightToLeft ? .center : .trailing).background(.card)",
        "VStack { Text(\"a\") Text(\"b\") }.margin(9).frame(width: 80).background(.card)",
        "VStack { Text(\"a\") Text(\"b\") }.background(.card)",
        "VStack { Text(\"a\") Text(\"b\") }.justify(.end).background(.card)",
        "HStack { Text(\"a\") Text(\"b\") }",
        "ZStack { Text(\"a\") Text(\"b\") }",
        "Rectangle().fill(.card)",
        "Button(\"a\")",
        "Text(\"a\").onTap { }",
        "ScrollView { Text(\"a\") }",
        "Grid(columns: [.fill, .fill]) { Text(\"a\") Text(\"b\") }",
        "Image(.cat)",
    ]
    .map(String::from)
    .into();
    views.extend([
        LIST.into(),
        format!("{LIST}.frame(height: 100)"),
        format!("ScrollView {{ {LIST} }}"),
        format!("VStack {{ Text(\"a\") {LIST}.grow() }}"),
        format!("VStack {{ {ROWS} }}"),
        format!("HStack {{ {ROWS} }}"),
        format!("VStack {{ {ROWS} }}.justify(.end).background(.card)"),
        format!("ZStack(alignment: .bottomTrailing) {{ VStack {{ {ROWS} }} Text(\"save\") }}"),
        format!("ZStack(alignment: .bottomTrailing) {{ HStack {{ {ROWS} }} Text(\"save\") }}"),
    ]);
    views
}

fn several_views() -> Vec<String> {
    vec![
        "Text(\"a\") Text(\"b\")".into(),
        "Rectangle().fill(.card).frame(height: 9) Text(\"b\").grow().background(.card)".into(),
        "Text(\"a\").margin(7) Text(\"b\").alignSelf(.trailing).frame(width: 50)".into(),
        format!("Text(\"a\") {LIST}"),
        format!("Text(\"a\") {LIST}.grow()"),
        format!("Text(\"a\") ScrollView {{ {LIST} }}"),
        format!("VStack {{ {ROWS} }} Text(\"b\").grow()"),
    ]
}

const FORMS: [(&str, &str); 24] = [
    ("state on = true\nif on { VIEWS }", ""),
    ("state on = false\nif on { Text(\"no\") } else { VIEWS }", ""),
    ("state on = false\nif on { } else { VIEWS }", ""),
    ("state on = true\nif on { if on { VIEWS } else { Text(\"no\") } }", ""),
    ("state n = 3\nif n == 1 { Text(\"no\") } else if n == 2 { Text(\"no\") } else { VIEWS }", ""),
    ("state kind: Kind = .a\nswitch kind { case .a: VIEWS\ncase .b: Text(\"no\") }", ""),
    ("Inside()", "component Inside { VIEWS }"),
    (
        "state k = 1\nInside(k: k)",
        "component Inside(k: int) { let m = k + 1\n VIEWS.accessibility(\"\\(m) of \\(m)\") }",
    ),
    ("state k = 1\nInside(k: k)", "component Inside(k: int) { let m = k + 1\n if m == 2 { VIEWS } }"),
    ("state k = 1\nlet m = k + 1\nif m == 9 { Text(\"\\(m)\") } else { VIEWS }", ""),
    ("state name: string? = \"a\"\nif let one = name { VIEWS } else { Text(\"no\") }", ""),
    ("Group { VIEWS }", ""),
    ("state on = false\nif on { Text(\"no\") Text(\"no\") } else { VIEWS }", ""),
    ("state on = true\nif on { VIEWS } else { Text(\"no\") Text(\"no\") }", ""),
    ("state on = false\nif on { for n in range(3) key n { Text(\"no\") } } else { VIEWS }", ""),
    ("state on = true\nif on { if on { VIEWS } else { Text(\"no\") Text(\"no\") } }", ""),
    ("state n = 3\nif n == 1 { Text(\"no\") } else if n == 2 { Text(\"no\") Text(\"no\") } else { VIEWS }", ""),
    ("state kind: Kind = .a\nswitch kind { case .a: VIEWS\ncase .b: Text(\"no\") Text(\"no\") }", ""),
    ("state kind: Kind = .b\nswitch kind { case .a: Text(\"no\") Text(\"no\")\ncase .b: VIEWS }", ""),
    ("state kind: Kind = .b\nswitch kind { case .a: Text(\"no\") Text(\"no\")\nelse: VIEWS }", ""),
    (
        "state k = 1\nInside(k: k)",
        "component Inside(k: int) { let m = k + 1\n if m == 9 { Text(\"no\") Text(\"no\") } else { VIEWS } }",
    ),
    ("state k = 1\nlet m = k + 1\nif m == 9 { Text(\"no\") Text(\"\\(m)\") } else { VIEWS }", ""),
    ("state name: string? = \"a\"\nif let one = name { VIEWS } else { Text(\"no\") Text(\"no\") }", ""),
    (
        "state k = 1\nif k == 1 { Inside(k: k) } else { Text(\"no\") Text(\"no\") }",
        "component Inside(k: int) { let m = k + 1\n if m == 2 { VIEWS } else { Text(\"no\") Text(\"no\") } }",
    ),
];

fn opened(main: &str, others: &str) -> Shown {
    whole(&format!("enum Kind {{ a, b }}\n{others}\ncomponent Main {{\n{main}\n}}\n"))
}

fn frames(page: &mut Shown) -> Vec<Vec<String>> {
    let mut at = |(width, height)| {
        page.view.resize(width, height, 1.0);
        page.update();
        let mut frames: Vec<String> = page.frames_where(|_| true).map(|frame| format!("{frame:?}")).collect();
        frames.sort();
        frames
    };
    let frames = SIZES.map(&mut at).into();
    at(SIZES[0]);
    frames
}

fn without_the_page_s_stack(mut around: Vec<Vec<String>>, direct: &[Vec<String>]) -> Vec<Vec<String>> {
    for (around, direct) in around.iter_mut().zip(direct) {
        if around.len() == direct.len() + 1 {
            let twice = around.windows(2).position(|two| two[0] == two[1] && two[0].starts_with("[0.0, 0.0,"));
            around.remove(twice.expect("the stack is as large as the view in it"));
        }
    }
    around
}

#[test]
fn a_page_that_begins_with_a_branch_or_a_let_is_laid_out_as_without_it() {
    let mut wrong = Vec::new();
    for views in single_views().iter().chain(&several_views()) {
        let direct = frames(&mut opened(views, ""));
        for (main, others) in FORMS {
            let mut around = opened(&main.replace("VIEWS", views), &others.replace("VIEWS", views));
            let around = without_the_page_s_stack(frames(&mut around), &direct);
            for ((direct, around), size) in direct.iter().zip(&around).zip(SIZES) {
                if around != direct {
                    wrong.push(format!("{main}\n{others}\n{views}\n{size:?}\n  {direct:.200?}\n  {around:.200?}\n"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} are different\n{}", wrong.len(), wrong.concat());
}

#[test]
fn each_view_of_a_branch_plays_its_own_transition() {
    let first = "Text(\"a\").transition(.fade)";
    let second = "Text(\"b\").transition(.slide(.bottom))";
    for (views, wanted) in [(first.to_string(), vec![FADES]), (format!("{first} {second}"), vec![FADES, SLIDES])] {
        for otherwise in ["Text(\"x\")", "Text(\"x\") Text(\"y\")"] {
            let main = format!("state on = true\nif on {{ {views} }} else {{ {otherwise} }}");
            let mut page = opened(&main, "");
            let on = page.view.slot("on").unwrap();
            for is_on in [false, true] {
                page.view.set(on, Value::Bool(is_on));
                page.update();
                let (drawing, motion) = (page.view.drawing().unwrap(), page.view.animations());
                let runs = drawing.entries().iter().flat_map(|entry| motion.runs(entry.item).to_vec());
                assert_eq!(runs.map(|run| run.property).collect::<Vec<_>>(), wanted, "{main} {is_on}");
                page.wait(2.0);
            }
        }
    }
}

#[test]
fn a_view_fills_the_page_again_each_time_its_branch_comes_back() {
    for view in single_views() {
        let direct = frames(&mut opened(&view, ""));
        let mut page = opened(&format!("state on = true\nif on {{ {view} }} else {{ Text(\"x\") Text(\"y\") }}"), "");
        let on = page.view.slot("on").unwrap();
        for is_on in [false, true, false, true] {
            page.view.set(on, Value::Bool(is_on));
            page.update();
            page.wait(2.0);
            if is_on {
                assert_eq!(without_the_page_s_stack(frames(&mut page), &direct), direct, "{view}");
            } else {
                assert_eq!(page.frames_of("y").next(), Some([0.0, 20.0, 8.0, 20.0]), "{view}");
            }
        }
    }
}

#[test]
fn what_is_written_counts_and_not_what_is_shown() {
    let shown = |main: &str, others: &str| {
        let page = opened(main, others);
        page.frames_of("a").next().unwrap()
    };
    let (alone, stacked) = ([0.0, 0.0, 400.0, 600.0], [7.0, 7.0, 8.0, 20.0]);
    let a = "Text(\"a\").margin(7)";
    for (main, others, wanted) in [
        ("state no = false\nif !no { A if no { Text(\"b\") } }", "", stacked),
        ("state no = false\nA if no { Text(\"b\") }", "", stacked),
        ("A if false { Text(\"b\") }", "", alone),
        ("Inside(isOn: false)", "component Inside(isOn: bool) { A if isOn { Text(\"b\") } }", alone),
        ("state no = false\nInside(isOn: no)", "component Inside(isOn: bool) { A if isOn { Text(\"b\") } }", stacked),
        ("A Inside(isOn: false)", "component Inside(isOn: bool) { if isOn { Text(\"b\") } }", alone),
        ("Group { A if false { Text(\"b\") } }", "", alone),
        ("A Group { if false { Text(\"b\") } }", "", alone),
        ("Group { Group { if false { Text(\"b\") } }.hidden() } A", "", alone),
        ("state no = false\nif !no { A Group { Inside() } }", "component Inside { if false { Text(\"b\") } }", alone),
        ("state no = false\nA Group { if no { Text(\"b\") } }", "", stacked),
        ("if true { A if false { Text(\"b\") } }", "", alone),
        ("state yes = true\nif yes { if false { Text(\"b\") } A }", "", alone),
        ("state kind: Kind = .b\nswitch kind { case .a: Text(\"b\")\ncase .b: A if false { Text(\"b\") } }", "", alone),
        ("state yes = true\nif yes { for n in range(1) key n { A } }", "", stacked),
        ("if true { A }", "", alone),
        ("if false { Text(\"b\") Text(\"b\") } else { A }", "", alone),
        ("state yes = true\nif yes { Inside() }", "component Inside { A content }", alone),
        ("state yes = true\nif yes { Inside { Text(\"b\") } }", "component Inside { A content }", stacked),
        ("state yes = true\nif yes { Inside { A } }", "component Inside { content }", alone),
    ] {
        assert_eq!(shown(&main.replace('A', a), &others.replace('A', a)), wanted, "{main}\n{others}");
    }
}

const TOP_LEVELS: [&str; 14] = [
    "Text(\"a\")",
    "Text(\"a\").frame(width: 50, height: 30)",
    "Text(\"a\").margin(7)",
    "Text(\"a\").frame(maxWidth: 60).padding(5)",
    "Rectangle()",
    "Text(\"a\") Text(\"bcd\")",
    "VStack { Text(\"a\") Text(\"bcd\") }.justify(.end)",
    "HStack { Text(\"a\") Text(\"bcd\").grow() }",
    "ZStack { Text(\"a\") Text(\"bcd\") }",
    "ScrollView { Text(\"a\") }",
    "List { for n in range(100) key n { Text(\"r\\(n)\") } }",
    "Text(\"a\") List { for n in range(100) key n { Text(\"r\\(n)\") } }.grow()",
    "for n in range(3) key n { Text(\"r\\(n)\") }",
    "for n in range(1) key n { Text(\"r\\(n)\") }",
];

const FORMS_OF_A_TOP_LEVEL: [(&str, &str, &str); 8] = [
    ("", "VIEWS", ""),
    ("", "Group { VIEWS }", ""),
    ("state on = true", "if on { VIEWS } else { Text(\"no\") Text(\"no\") }", ""),
    ("state on = false", "if on { Text(\"no\") } else { VIEWS }", ""),
    ("state on = true", "if on { if on { VIEWS } else { Text(\"no\") } }", ""),
    ("state on = true", "if on { Group { VIEWS } }", ""),
    ("", "Inside()", "component Inside() { VIEWS }"),
    (
        "state k = 1",
        "Inside(k: k)",
        "component Inside(k: int) { let m = k * k + 1  if m == 2 && m < 9 { VIEWS } else { Text(\"no\") Text(\"no\") } }",
    ),
];

pub fn placed(document: Document, right_to_left: bool) -> String {
    let all = without_twins(frames(&mut Shown::laid_out(document, &[], right_to_left)));
    let told = SIZES.iter().zip(&all).map(|((width, height), frames)| {
        let frames = in_runs(frames.iter().map(|frame| frame_of(frame)).collect());
        format!("on {width} x {height}\n{}", frames.iter().map(|run| format!("    {run}\n")).collect::<String>())
    });
    told.collect()
}

fn frame_of(told: &str) -> [f64; 4] {
    let numbers: Vec<f64> = told.trim_matches(['[', ']']).split(", ").map(|number| number.parse().unwrap()).collect();
    numbers.try_into().unwrap()
}

fn in_runs(mut frames: Vec<[f64; 4]>) -> Vec<String> {
    frames.sort_by(|a, b| [0, 2, 3, 1].map(|n| a[n].total_cmp(&b[n])).into_iter().fold(Equal, Ordering::then));
    let mut runs = Vec::new();
    let mut from = 0;
    while from < frames.len() {
        let next_to = |a: [f64; 4], b: [f64; 4], step: f64| [a[0], a[1] + step, a[2], a[3]] == b;
        let step = frames.get(from + 1).map_or(0.0, |next| next[1] - frames[from][1]);
        let more = frames[from..].windows(2).take_while(|two| next_to(two[0], two[1], step)).count();
        let [x, y, width, height] = frames[from];
        let first = format!("{x} {y}, {width} x {height}");
        runs.push(if more == 0 { first } else { format!("{first} and {more} more, one every {step}") });
        from += more + 1;
    }
    runs
}

fn top_level_case(views: &str, right_to_left: bool) -> String {
    format!("{views} {}", if right_to_left { "from right to left" } else { "from left to right" })
}

#[test]
fn a_page_s_top_level_is_laid_out_as_in_the_old_language() {
    let mut kept = Kept::of("a_page_s_top_level_is_laid_out_as_in_the_old_language");
    let mut wrong = Vec::new();
    for views in TOP_LEVELS {
        for right_to_left in [false, true] {
            let case = top_level_case(views, right_to_left);
            let found = FORMS_OF_A_TOP_LEVEL.iter().map(|(state, main, others)| {
                let page = format!(
                    "{}\ncomponent Main {{\n{state}\n{}\n}}",
                    others.replace("VIEWS", views),
                    main.replace("VIEWS", views)
                );
                (main, placed(document(&page), right_to_left))
            });
            let found: Vec<_> = found.collect();
            let answer = kept.answer(&case, |_| found[0].1.clone()).unwrap_or_else(|| panic!("no answer for {case}"));
            wrong.extend(
                found.iter().filter_map(|(main, found)| difference(&format!("{case} in {main}"), found, &answer)),
            );
        }
    }
    assert!(wrong.is_empty(), "{} are different\n{}", wrong.len(), wrong.join("\n"));
}

fn without_twins(mut frames: Vec<Vec<String>>) -> Vec<Vec<String>> {
    frames.iter_mut().for_each(Vec::dedup);
    frames
}

fn marked(page: &Document) -> Vec<NodeKind> {
    page.nodes.iter().filter(|node| node.prop(PropKey::Alone).is_some()).map(|node| node.kind).collect()
}

#[test]
fn just_the_views_that_stand_alone_have_the_mark() {
    use NodeKind::{Hstack, Rect, Scroll, Text, Vstack};
    let states = "state on = true state rows = [1] state kind: Kind = .a state name: string? = nil";
    for (views, wanted) in [
        ("Text(\"a\")", vec![]),
        ("Text(\"a\") Text(\"b\")", vec![]),
        ("Text(\"a\") if on { Text(\"b\") }", vec![]),
        ("if on { Text(\"a\") } if on { Text(\"b\") }", vec![]),
        ("for row in rows key row { Text(\"a\") }", vec![]),
        ("if on { for row in rows key row { Text(\"a\") } }", vec![]),
        ("if on { Text(\"a\") }", vec![Text]),
        ("if on { Text(\"a\") Text(\"b\") } else { Rectangle() }", vec![Rect]),
        ("if on { Text(\"a\") } else if name != nil { HStack { Text(\"b\") } } else { }", vec![Text, Hstack]),
        ("if let one = name { Text(one) } else { VStack { Text(\"b\") } }", vec![Text, Vstack]),
        ("switch kind { case .a: Text(\"a\")\ncase .b: Rectangle() Rectangle() }", vec![Text]),
        ("Group { Group { Text(\"a\") } }", vec![Text]),
        ("if on { List { for row in rows key row { Text(\"a\") } } }", vec![Scroll]),
        ("if on { Pair() }", vec![]),
        ("if on { if false { Text(\"b\") } Rectangle() }", vec![Rect]),
    ] {
        let page = document(&format!(
            "enum Kind {{ a, b }}\ncomponent Pair {{ Text(\"a\") Text(\"b\") }}\ncomponent Main {{ {states}\n{views} }}"
        ));
        assert_eq!(marked(&page), wanted, "{views}");
        let root = &page.nodes[page.root as usize];
        assert!(!root.kind.is_transparent() && root.prop(PropKey::Alone).is_none(), "{views}");
    }
}
