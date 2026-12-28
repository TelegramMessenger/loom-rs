use loom_page::pointer::{DOWN, LEAVE, LEFT, MOVE, Pointer, TOUCH, UP};
use loom_page::{PropKey, Value};

use crate::shown::Shown;
use crate::written::{document, page, whole};

const EVENT: &str = "event at(name: string, inside: bool, x: number, y: number)";

fn open(states: &str, views: &str) -> Shown {
    whole(&with_states(states, views))
}

fn with_states(states: &str, views: &str) -> String {
    let heard = |name: &str| format!(".onHover {{ e => emit at({name}, e.inside, e.x, e.y) }}");
    let views = views.split("@").enumerate().map(|(n, part)| match (n, part.split_once('#')) {
        (0, _) => part.to_owned(),
        (_, Some((name, rest))) => heard(name) + rest,
        _ => panic!("a name ends with #: {part}"),
    });
    format!("component Main {{ {EVENT} {states} VStack {{ {} }} }}", views.collect::<String>())
}

fn heard(page: &mut Shown) -> Vec<String> {
    let did = page.did();
    let lines = did.lines().map(|line| {
        let plain = ["emit at[", "]", "String(", "Bool(", "Double(", "Int(", ")", "\""];
        plain.iter().fold(line.to_owned(), |line, part| line.replace(part, ""))
    });
    lines.collect()
}

fn moved(page: &mut Shown, x: f64, y: f64) -> Vec<String> {
    page.at(MOVE, 0, x, y);
    heard(page)
}

#[test]
fn a_block_hears_where_the_pointer_comes_moves_and_was_last() {
    let mut page = open("", "Rectangle().frame(width: 100, height: 50).padding(10)@\"a\"#");
    assert_eq!(moved(&mut page, 30.0, 20.5), ["a, true, 30, 20.5"]);
    assert_eq!(moved(&mut page, 31.0, 20.5), ["a, true, 31, 20.5"]);
    assert_eq!(moved(&mut page, 31.0, 20.5), [""; 0]);
    page.wait(1.0);
    assert_eq!(heard(&mut page), [""; 0]);
    assert_eq!(moved(&mut page, 300.0, 200.0), ["a, false, 31, 20.5"]);
    assert_eq!(moved(&mut page, 301.0, 200.0), [""; 0]);
    assert_eq!(moved(&mut page, 1.0, 1.0), ["a, true, 1, 1"]);
    page.at(LEAVE, 0, 0.0, 0.0);
    assert_eq!(heard(&mut page), ["a, false, 1, 1"]);
}

#[test]
fn a_block_that_reads_no_place_runs_on_coming_and_leaving_only() {
    for block in [".onHover { e => n += e.inside ? 1 : 10 }", ".onHover { n += 1 }"] {
        let document = page(&format!("Rectangle(){block} Text(\"\\(n)\")"));
        assert!(document.nodes.iter().all(|node| node.prop(PropKey::HoverPoint).is_none()), "{block}");
    }
    for block in ["part = e.x", "part = e.inside ? e.y : 0", "let at = e; part = at.x", "if on { part = e.y }"] {
        let document = page(&format!("Rectangle().onHover {{ e => {block} }}"));
        assert!(document.nodes.iter().any(|node| node.prop(PropKey::HoverPoint).is_some()), "{block}");
    }
    let mut page = whole(
        "component Main { state n = 0 VStack { Rectangle().frame(width: 100, height: 50).onHover { e => n += e.inside ? 1 : 10 } } }",
    );
    let n = |page: &Shown| page.view.slots()[page.view.slot("n").unwrap()].clone();
    for x in 0..5 {
        page.at(MOVE, 0, 10.0 + f64::from(x), 10.0);
    }
    assert_eq!(n(&page), Value::Int(1));
    page.at(MOVE, 0, 300.0, 10.0);
    assert_eq!(n(&page), Value::Int(11));
}

#[test]
fn a_view_that_moves_under_a_still_pointer_hears_its_new_place() {
    let mut page = open(
        "state above = 20",
        "VStack { Rectangle().frame(width: 100, height: above) Rectangle().frame(width: 100, height: 200)@\"a\"# }",
    );
    assert_eq!(moved(&mut page, 30.0, 60.0), ["a, true, 30, 40"]);
    page.set("above", Value::Int(35));
    assert_eq!(heard(&mut page), ["a, true, 30, 25"]);
    page.set("above", Value::Int(90));
    assert_eq!(heard(&mut page), ["a, false, 30, 25"]);

    let rows = "List { for r in all key r { Rectangle().frame(height: 40)@\"\\(r)\"# } }.grow()";
    let mut page = open("state all: [int] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18]", rows);
    assert_eq!(moved(&mut page, 30.0, 50.0), ["2, true, 30, 10"]);
    page.scroll(5.0);
    assert_eq!(heard(&mut page), ["2, true, 30, 15"]);
    page.scroll(45.0);
    assert_eq!(heard(&mut page), ["2, false, 30, 15", "3, true, 30, 15"]);
}

#[test]
fn a_disabled_view_hears_nothing_and_one_that_gets_disabled_hears_it_left() {
    let mut page = open("state isOff = true", "Rectangle().frame(width: 100, height: 50)@\"a\"#.disabled(isOff)");
    assert_eq!(moved(&mut page, 30.0, 20.0), [""; 0]);
    page.set("isOff", Value::Bool(false));
    assert_eq!(heard(&mut page), ["a, true, 30, 20"]);
    page.set("isOff", Value::Bool(true));
    assert_eq!(heard(&mut page), ["a, false, 30, 20"]);
}

#[test]
fn each_of_two_views_one_in_the_other_hears_its_own_place() {
    let mut page = open("", "Rectangle().frame(width: 40, height: 20)@\"in\"#.padding(10)");
    drop(page.did());
    assert_eq!(moved(&mut page, 1.0, 1.0).len(), 1);
    let mut page = open("", "VStack { Rectangle().frame(width: 40, height: 20)@\"in\"# }.padding(10)@\"out\"#");
    assert_eq!(moved(&mut page, 5.0, 5.0), ["out, true, 5, 5"]);
    assert_eq!(moved(&mut page, 15.0, 16.0), ["out, true, 15, 16", "in, true, 5, 6"]);
    assert_eq!(moved(&mut page, 16.0, 16.0), ["out, true, 16, 16", "in, true, 6, 6"]);
    assert_eq!(moved(&mut page, 5.0, 5.0), ["in, false, 6, 6", "out, true, 5, 5"]);
}

#[test]
fn a_view_that_goes_while_it_is_hovered_hears_its_last_place() {
    let mut page =
        open("state isThere = true", "if isThere { Rectangle().frame(width: 100, height: 50)@\"a\"# } Text(\"b\")");
    assert_eq!(moved(&mut page, 30.0, 20.0), ["a, true, 30, 20"]);
    page.set("isThere", Value::Bool(false));
    assert_eq!(heard(&mut page), ["a, false, 30, 20"]);
}

#[test]
fn a_place_is_measured_as_a_tap_s_is() {
    for views in [
        "Rectangle().frame(width: 100, height: 50)",
        "Rectangle().frame(width: 100, height: 50).scale(2)",
        "Rectangle().frame(width: 100, height: 50).scale(0.5)",
        "Rectangle().frame(width: 100, height: 50).rotation(30)",
        "Rectangle().frame(width: 100, height: 50).offset(x: 12, y: 3)",
        "HStack { Text(\"a\") Rectangle().frame(width: 100, height: 50) }.padding(8)",
    ] {
        for is_right_to_left in [false, true] {
            let tap = ".onTap { e => emit at(\"a\", true, e.x, e.y) }";
            let document = document(&with_states("", &format!("{views}@\"a\"#{tap}")));
            let mut page = Shown::laid_out(document, &[], is_right_to_left);
            let mut places = 0;
            for (x, y) in [(20.0, 25.0), (45.0, 30.0), (60.0, 20.0), (330.0, 20.0), (350.0, 30.0), (380.0, 25.0)] {
                let hovered = moved(&mut page, x, y);
                page.at(DOWN, LEFT, x, y);
                page.at(UP, LEFT, x, y);
                let tapped = heard(&mut page);
                if let Some(tapped) = tapped.last() {
                    assert_eq!(hovered.last(), Some(tapped), "{views}, {is_right_to_left}");
                    places += 1;
                }
            }
            assert!(places > 1, "{views}, {is_right_to_left}");
        }
    }
}

#[test]
fn hovering_goes_on_while_a_button_or_a_finger_is_down() {
    let mut page =
        open("state far = 0.0", "Rectangle().frame(width: 100, height: 50)@\"a\"#.onDrag { e => far = e.dx }");
    assert_eq!(moved(&mut page, 30.0, 20.0), ["a, true, 30, 20"]);
    page.at(DOWN, LEFT, 30.0, 20.0);
    page.at(MOVE, LEFT, 40.0, 20.0);
    page.at(MOVE, LEFT, 200.0, 20.0);
    page.at(UP, LEFT, 200.0, 20.0);
    assert_eq!(heard(&mut page), ["a, true, 40, 20", "a, false, 40, 20"]);

    let mut finger = |action: u32, x: f64| {
        page.now += 0.01;
        page.view.pointer(&Pointer { action, kind: TOUCH, id: 3, x, y: 20.0, time: page.now, ..Pointer::default() });
        page.update();
        heard(&mut page)
    };
    assert_eq!(finger(DOWN, 30.0), ["a, true, 30, 20"]);
    assert_eq!(finger(MOVE, 32.0), ["a, true, 32, 20"]);
    assert_eq!(finger(UP, 32.0), ["a, false, 32, 20"]);
}
