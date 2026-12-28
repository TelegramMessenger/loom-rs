use loom_page::pointer::{MOUSE, MOVE, Pointer};
use loom_page::{Node, NodeKind, Prop, PropKey, PropValue, Value, file};

use crate::shown::Shown;
use crate::written::{document, whole, why_not_whole};

const COUNTER: &str = "
component Counter(title: string, by: int = 1) {
    event done(title: string, count: int)
    state count = once(by * 10)
    state isOpen = false
    let both = [title, \"\\(count)\"].filter(x => x != \"\").count() + count
    VStack {
        Text(\"\\(title): \\(count)\").onTap { count = count + by }
        if isOpen { Text(\"\\(title) is open, \\(both) \\(both)\") }
        Text(\"open \\(title)\").onTap { isOpen = !isOpen }
        Text(\"done \\(title)\").onTap { emit done(title, count) }
    }
}
";

#[test]
fn each_use_has_its_own_states() {
    let mut shown = whole(&format!(
        "{COUNTER}
        component Main(a: string = \"a\") {{
            VStack {{ Counter(title: a) Counter(title: \"b\", by: 5) }}
        }}"
    ));
    assert_eq!(shown.texts(), ["a: 10", "open a", "done a", "b: 50", "open b", "done b"]);
    shown.click("a: 10");
    shown.update();
    shown.click("open b");
    shown.update();
    assert_eq!(shown.texts(), ["a: 11", "open a", "done a", "b: 50", "b is open, 52 52", "open b", "done b"]);
    shown.click("b: 50");
    shown.set("a", Value::string("c"));
    shown.update();
    assert_eq!(shown.texts(), ["c: 11", "open c", "done c", "b: 55", "b is open, 57 57", "open b", "done b"]);
    shown.did();
    shown.click("done b");
    assert_eq!(shown.did(), "emit done[String(\"b\"), Int(55)]\n");
}

fn with_a_state(inside: &str, using: &str) -> String {
    format!(
        "component Part(title: string = \"t\") {{
            event done(n: int)
            state n = 1
            state words = \"w\"
            {inside}
        }}
        component Main(all: [int] = [1, 2]) {{ {using} }}"
    )
}

#[test]
fn what_a_component_with_a_state_cannot_do_yet_is_named() {
    let rows = "VStack { for i in all key i { Part() } }";
    for (inside, using, what) in [
        ("Text(\"a\")", "Part().padding(2)", "A modifier on a component with a state"),
        ("Text(\"a\")", "Part().onDone { save(1) }", "A block for an event of a component with a state"),
        ("TextField(text: $words)", "Part()", "A control bound to a state of a component"),
        ("List { Text(\"a\") }", "Part()", "A List in a component with a state"),
        (
            "VStack { Text(\"a\") }.contentAnimation(.easeOut(0.2))",
            "Part()",
            ".contentAnimation in a component with a state",
        ),
        ("Text(\"a\").onTap { after(1) { n = 2 } }", "Part()", "A timer or a wait in a component with a state"),
        ("Text(\"a\").id(words)", rows, ".id in a component with a state in a row"),
        ("Text(\"a\") Text(\"b\")", rows, "A component with a state and more than one view in a row"),
    ] {
        let why = why_not_whole(&with_a_state(inside, using));
        assert!(why.ends_with(&format!(" {what} can't be compiled")), "{inside} {using}: {why}");
    }
}

#[test]
fn a_component_with_a_state_reads_the_page_s_surroundings() {
    let mut shown = whole(
        "environment gap: int = 4
        component Part {
            state n = 1
            Text(\"\\(env.gap) \\(n)\").onTap { n = n + env.gap }
        }
        component Main(gap: int = 6) {
            VStack { Part() VStack { Part() }.environment(gap: gap) }
        }",
    );
    assert_eq!(shown.texts(), ["4 1", "6 1"]);
    shown.click("6 1");
    shown.update();
    assert_eq!(shown.texts(), ["4 1", "6 7"]);
    shown.set("gap", Value::Int(8));
    shown.update();
    assert_eq!(shown.texts(), ["4 1", "8 7"]);
}

#[test]
fn a_component_with_a_state_follows_the_page_s_surroundings_as_they_change() {
    let mut shown = whole(
        "environment gap: int = 4
        component Inner { state n = 1 Text(\"in \\(env.gap + n) \\(env.dark)\") }
        component Part {
            state n = 1
            let wide = env.gap * 10
            VStack { Text(\"\\(env.gap) \\(wide)\").onTap { n = n + env.gap } Text(\"n \\(n)\") Inner() }
        }
        component Main { VStack { for i in [1] key i { Part() } } }",
    );
    assert_eq!(shown.texts(), ["4 40", "n 1", "in 5 false"]);
    shown.set("env.gap", Value::Int(7));
    shown.update();
    assert_eq!(shown.texts(), ["7 70", "n 1", "in 8 false"]);
    shown.click("7 70");
    shown.set("env.dark", Value::Bool(true));
    shown.update();
    assert_eq!(shown.texts(), ["7 70", "n 8", "in 8 true"]);
}

#[test]
fn a_row_that_comes_back_starts_anew_and_the_others_keep_their_states() {
    let mut shown = whole(
        "component Part(i: int) {
            state n = 0
            Text(\"\\(i): \\(n)\").onTap { n = n + 1 }
        }
        component Main(all: [int] = [1, 2, 3]) { VStack { for i in all key i { Part(i: i) } } }",
    );
    let list = |all: &[i64]| Value::list(all.iter().map(|&n| Value::Int(n)).collect::<Vec<_>>());
    for text in ["1: 0", "2: 0", "3: 0"] {
        shown.click(text);
        shown.update();
    }
    shown.set("all", list(&[3, 1]));
    shown.update();
    assert_eq!(shown.texts(), ["3: 1", "1: 1"]);
    shown.set("all", list(&[2, 3, 1, 4]));
    shown.update();
    assert_eq!(shown.texts(), ["2: 0", "3: 1", "1: 1", "4: 0"]);
}

#[test]
fn a_mistake_in_one_use_leaves_the_others_as_they_are() {
    let mut shown = whole(
        "component Part(all: [int]) {
            state at = 0
            Text(\"\\(all[at])\").onTap { at = at + 1 }
        }
        component Main { VStack { Part(all: [1, 2]) Part(all: [7, 8, 9]) } }",
    );
    for text in ["1", "2", "7"] {
        shown.click(text);
        shown.update();
    }
    let faults = shown.faults();
    assert_eq!(faults.len(), 1, "{faults:?}");
    assert!(faults[0].starts_with("index Part "), "{faults:?}");
    assert!(shown.texts().contains(&"8".to_owned()), "{:?}", shown.texts());
}

#[test]
fn a_list_beside_a_component_with_more_values_than_the_page_loads_more() {
    let mut shown = whole(
        "component Part(a: int, b: int, c: int, d: int) {
            state e = 5
            state f = 6
            Text(\"\\(a + b + c + d) \\(e) \\(f)\").onTap { f = f + 1 }
        }
        component Main(all: [int] = [1, 2, 3], isLoading: bool = false) {
            VStack {
                Part(a: 1, b: 2, c: 3, d: 4)
                List { for i in all key i { Text(\"row \\(i)\") } }.onLoadMore(when: !isLoading) { save(all.count()) }
            }
        }",
    );
    assert_eq!(shown.did().matches("save").count(), 1);
    shown.click("10 5 6");
    shown.update();
    shown.set("isLoading", Value::Bool(true));
    shown.update();
    assert_eq!(shown.did().matches("save").count(), 0);
    shown.set("all", Value::list((1..=4).map(Value::Int).collect()));
    shown.set("isLoading", Value::Bool(false));
    shown.update();
    assert_eq!(shown.did().matches("save").count(), 1);
    assert_eq!(shown.texts(), ["10 5 7", "row 1", "row 2", "row 3", "row 4"]);
}

fn hover(shown: &mut Shown, text: &str) {
    let (x, y) = shown.place_of(text);
    shown.view.pointer(&Pointer { action: MOVE, kind: MOUSE, x, y, ..Pointer::default() });
    shown.update();
}

#[test]
fn a_hovered_component_that_goes_hears_it_and_leaves_the_page_alone() {
    let mut shown = whole(
        "component Part(name: string, more: int) {
            event left(name: string, moves: int)
            state moves = 0
            Text(\"\\(name) \\(moves)\").onHover { e =>
                moves = moves + more
                if !e.inside { emit left(name, moves) }
            }
        }
        component Main(count: int = 5, rows: [string] = [\"a\", \"b\"]) {
            VStack { Text(\"count \\(count)\") for r in rows key r { Part(name: r, more: 100) } }
        }",
    );
    hover(&mut shown, "a 0");
    assert_eq!(shown.texts(), ["count 5", "a 100", "b 0"]);
    shown.did();
    shown.set("rows", Value::list(["b", "c", "d"].map(Value::string).to_vec()));
    shown.update();
    assert_eq!(shown.did(), "emit left[String(\"a\"), Int(200)]\n");
    assert_eq!(shown.texts()[0], "count 5");
    assert!(shown.texts().contains(&"c 0".to_owned()) && shown.texts().contains(&"d 0".to_owned()));
}

#[test]
fn a_focused_component_that_goes_hears_it_and_leaves_the_page_alone() {
    let mut shown = whole(
        "component Part(a: int, b: int) {
            event moved(count: int)
            state count = 0
            Button(\"b \\(count)\").onTap { count = 1 }.onFocus { e => count = count + 100; emit moved(count) }
        }
        component Main(n: int = 5, isShown: bool = true) {
            VStack { Text(\"\\(n)\") if isShown { Part(a: 1, b: 2) } }
        }",
    );
    shown.key("tab", 0);
    assert_eq!(shown.texts(), ["5", "b 100"]);
    shown.did();
    shown.set("isShown", Value::Bool(false));
    shown.update();
    assert_eq!(shown.texts(), ["5"]);
    assert_eq!(shown.did(), "emit moved[Int(200)]\n");
}

#[test]
fn rows_of_a_component_directly_in_a_list_read_its_own_values() {
    let mut shown = whole(
        "component Rows(all: [int]) {
            state n = 40
            for i in all key i { Text(\"\\(i) \\(n)\").onTap { n = n + 1 } }
        }
        component Main(all: [int] = [1, 2, 3], other: int = 77) { List { Rows(all: all) Rows(all: [9]) } }",
    );
    assert_eq!(shown.texts(), ["1 40", "2 40", "3 40", "9 40"]);
    shown.click("2 40");
    shown.update();
    assert_eq!(shown.texts(), ["1 41", "2 41", "3 41", "9 40"]);
    shown.set("all", Value::list([4, 3].map(Value::Int).to_vec()));
    shown.update();
    assert_eq!(shown.texts(), ["4 41", "3 41", "9 40"]);
}

#[test]
fn a_spacer_in_a_component_with_a_state_lies_along_what_is_around_it() {
    let places = |state: &str| {
        let shown = whole(&format!(
            "component Gap {{ {state} Text(\"a\") Spacer(min: 100) Text(\"b\") }}
            component Outer {{ {state} Gap() Text(\"c\") }}
            component Main {{ VStack {{ HStack {{ Outer() }}.frame(width: 50) VStack {{ Outer() }} Text(\"below\") }} }}"
        ));
        let entries = shown.view.drawing().unwrap().entries();
        let texts = entries
            .iter()
            .filter(|e| shown.view.document().nodes[shown.view.items().node(e.item) as usize].kind == NodeKind::Text);
        texts.map(|e| shown.view.layout().unwrap().frame(e.item)).collect::<Vec<_>>()
    };
    assert_eq!(places("state own = 0"), places(""));
}

#[test]
fn a_component_in_a_file_of_an_older_version_is_refused() {
    let mut page = document("component Main { VStack { Text(\"a\") } }");
    let at = page.nodes.len() as i32;
    let number = Prop::new(PropKey::Value, PropValue::Constant(Value::Int(0)));
    page.nodes.push(Node::new(NodeKind::Component, vec![number], Vec::new()));
    let root = page.root as usize;
    page.nodes[root].children.push(at);
    let error = file::read(&file::write(&page)).unwrap_err();
    assert_eq!(&*error.message, "a component in an older file");
}
