use loom_page::Value;
use loom_page::drawing::Content;

use crate::shown::Shown;
use crate::written::whole;

fn texts(page: &Shown) -> Vec<String> {
    let drawing = page.view.drawing().unwrap();
    let text = |content: &Content| match content {
        Content::Text(text) => Some(text.runs.iter().map(|run| &*run.text).collect()),
        _ => None,
    };
    drawing.entries().iter().filter_map(|entry| text(&drawing.look(entry).content)).collect()
}

fn clicked(source: &str) -> Shown {
    let mut page = whole(source);
    page.click("go");
    page
}

#[test]
fn what_stands_behind_an_if_let_counts_in_an_action() {
    for (on, expected) in [(true, "save[Int(1)]\n"), (false, "save[Double(0.0)]\n")] {
        let action = "if let b = a && on { save(b) } else { save(0) }";
        let source = format!(
            "component Main {{ state a: int? = 1 state on = {on} Text(\"go\").onTap {{ {action}; on = !on; a = 1 }} }}"
        );
        assert_eq!(clicked(&source).did(), expected, "{on}");
    }
}

#[test]
fn what_stands_behind_an_if_let_counts_among_the_views() {
    for (a, expected) in [(Value::Int(3), "no"), (Value::Int(6), "large"), (Value::Null, "no")] {
        let mut page = whole(
            "component Main(a: int?) { VStack { if let b = a && b > 5 { Text(\"large\") } else { Text(\"no\") } } }",
        );
        page.set("a", a);
        assert_eq!(texts(&page), [expected]);
    }
}

#[test]
fn an_if_let_takes_a_0_since_it_is_there() {
    let mut page =
        whole("component Main(a: int?) { VStack { if let b = a { Text(\"has \\(b)\") } else { Text(\"no\") } } }");
    assert_eq!(texts(&page), ["no"]);
    page.set("a", Value::Int(0));
    assert_eq!(texts(&page), ["has 0"]);
}

#[test]
fn two_debounces_of_a_component_run_apart() {
    let mut page = whole(
        "component Main { VStack {
            Text(\"one\").onTap { debounce(1) { save(1) } }
            Text(\"two\").onTap { debounce(1) { save(2) } }
        } }",
    );
    page.click("one");
    page.click("two");
    page.click("one");
    assert_eq!(page.did(), "");
    page.wait(1.1);
    assert_eq!(page.did(), "save[Double(2.0)]\nsave[Double(1.0)]\n");
}

#[test]
fn a_debounce_belongs_to_the_component_that_it_stands_in() {
    let parts: String = (1..=12).map(|n| format!("Part({n}) ")).collect();
    let mut page = whole(&format!(
        "component Part(n: int) {{ Text(\"part \\(n)\").onTap {{ debounce(1) {{ save(n) }} }} }}
        component Main {{ VStack {{ {parts} }} }}"
    ));
    (1..=12).for_each(|n| page.click(&format!("part {n}")));
    page.wait(1.1);
    let expected: String = (1..=12).map(|n| format!("save[Int({n})]\n")).collect();
    assert_eq!(page.did(), expected);
}

#[test]
fn a_throttle_runs_at_once_and_then_not_before_its_time() {
    let mut page = clicked("component Main { state n = 0 Text(\"go\").onTap { n += 1; throttle(1) { save(n) } } }");
    assert_eq!(page.did(), "save[Int(1)]\n");
    page.click("go");
    assert_eq!(page.did(), "");
    page.wait(1.1);
    page.did();
    page.click("go");
    assert_eq!(page.did(), "save[Int(3)]\n");
}

#[test]
fn all_cases_come_in_the_order_that_they_are_written_in() {
    let page = whole(
        "enum Way { up, down, across }
        component Main { VStack { for way in Way.allCases key way {
            Text(switch way { case .up: \"1\" case .down: \"2\" case .across: \"3\" })
        } } }",
    );
    assert_eq!(texts(&page), ["1", "2", "3"]);
}

#[test]
fn the_app_gets_the_default_of_its_action() {
    let mut page = clicked(
        "extern action tell(n: int, m: int = 7)
        component Main { Text(\"go\").onTap { tell(1); tell(1, m: 2) } }",
    );
    assert_eq!(page.did(), "tell[Int(1), Int(7)]\ntell[Int(1), Int(2)]\n");
}

#[test]
fn a_sign_is_written_with_its_number() {
    assert_eq!(texts(&whole("component Main { Text(\"a\\u{41}b\\u{1F600}\") }")), ["aAb\u{1F600}"]);
}
