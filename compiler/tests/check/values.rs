use loom_compiler::next::show;

use crate::quick::quick;
use crate::support::with;

fn shown(text: &str) -> String {
    let checked = with(text, Some("Page"), &[]);
    assert_eq!(checked.told(), "", "{text}");
    show::page(checked.page.as_ref().unwrap())
}

fn tapped(states: &str, action: &str) -> String {
    let page = format!("component Page {{\n{states}\nButton(\"\").onTap {{ {action} }}\n}}\n");
    let shown = shown(&page);
    shown.lines().skip_while(|line| !line.contains("onTap")).nth(1).unwrap().trim().to_owned()
}

#[test]
fn a_change_reads_the_same_item_that_it_sets() {
    let states = "state rows = [1, 2]\nstate at = 0\nstate on = [true]\nstate deep: [[int]] = []";
    for action in ["rows[at] += 1", "on[at].toggle()", "deep[at][0] += 1", "rows[at] -= rows[0]"] {
        let statement = tapped(states, action);
        let names: Vec<&str> = statement.split(|c: char| !c.is_alphanumeric() && c != '#').collect();
        let at: Vec<&&str> = names.iter().filter(|name| name.starts_with("at#")).collect();
        assert!(at.len() >= 2 && at.iter().all(|name| name == &at[0]), "{statement}");
    }
    shown("component Page { state a = [1]\nButton(\"\").onTap { a[a.count(x => x > 1)] += 1 } }");
}

#[test]
fn a_dot_takes_its_type_from_a_value_beside_it() {
    for value in [
        "switch e { case .a: .clear case .b: c }",
        "switch e { case .a: .clear else: c }",
        "switch e { case .a: .clear case .b: switch e { case .a: .black case .b: c } }",
        "a ? .clear : c",
        "a ? .clear : a ? .black : c",
        "[.clear, c][0]",
        "[\"x\": .clear, \"y\": c][\"x\"]",
    ] {
        let used = if value.ends_with("[\"x\"]") { "d ?? c" } else { "d" };
        shown(&format!(
            "enum E {{ a, b }}\ncomponent Page(c: color, e: E, a: bool) {{ let d = {value}\nText(\"\").foreground({used}) }}\n"
        ));
    }
}

#[test]
fn lets_of_a_component_stand_in_the_order_they_need() {
    let text = "component Page { let a = b + 1\nlet b = c()\nlet d = 2\nfunc c() -> int = d\nText(\"\\(a)\") }";
    let shown = shown(text);
    let at = |name: &str| shown.find(&format!("let {name}#")).unwrap_or_else(|| panic!("{name} in {shown}"));
    assert!(at("d") < at("b") && at("b") < at("a"), "{shown}");
}

#[test]
fn nested_values_take_no_longer_than_their_length() {
    let mut value = "e".to_owned();
    let mut body = "e".to_owned();
    for _ in 0..40 {
        value = format!("switch {value} {{ case .a: .a case .b: e }}");
    }
    for _ in 0..24 {
        body = format!("[1].map(x => switch e {{ case .a: .a case .b: {body} }})[0]");
    }
    let of = |value: &str| {
        format!("enum E {{ a, b }}\ncomponent Page(e: E) {{ let a: E = {value}\nif a == .a {{ Text(\"\") }} }}\n")
    };
    for text in [of(&value), of(&value).replace("a: E", "a"), of(&body), of(&body).replace("a: E", "a")] {
        quick(&text[..200], || shown(&text));
    }
}

#[test]
fn a_modifier_finds_the_views_of_a_component_through_many_others() {
    let mut text = "component Page { A0().bold() }\ncomponent A40 { Text(\"\") }\n".to_owned();
    for i in 0..40 {
        text += &format!("component A{i} {{ if true {{ A{0}() }} else {{ A{0}() }} }}\n", i + 1);
    }
    quick(&text[..200], || shown(&text));
}

#[test]
fn a_value_for_a_modifier_has_a_type_of_its_own() {
    for view in ["Image(.a)", "Rectangle()", "Text(\"a\")", "Toggle($on)", "Pic()"] {
        for restart in ["on", "id"] {
            let text = format!(
                "extern image a\ncomponent Pic {{ Image(.a) }}\ncomponent Page(id: int) {{ state on = \
                 false\n{view}.keyframes(x: [0, 9], duration: 1, restart: {restart}) }}\n"
            );
            assert_eq!(with(&text, Some("Page"), &[]).told(), "", "{view} {restart}");
        }
    }
}
