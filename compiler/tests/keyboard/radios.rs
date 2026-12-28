use loom_page::keys::Taken;
use loom_page::pointer::{DOWN, Pointer, UP};
use loom_page::view::{FOCUSABLE, Role, SELECTED, To};
use loom_page::{Value, json};

use crate::page::Page;

const SIZE: (f64, f64) = (400.0, 600.0);

const PRIVACY: &str = r#"component Choice(title: string, selected: bool) {
    HStack(spacing: 8) {
        RadioButton(selected, true)
        Text(title)
        Spacer()
    }.frame(height: 40).fillWidth()
}

component Page(
    off: int = -1,
    shown: bool = true,
    tall: number = 10.0,
    names: [string] = ["Everybody", "Contacts", "Nobody"]
) {
    state chosen = 1
    state offset = 0.0

    ScrollView(offset: $offset) {
        VStack(spacing: 16, alignment: .center) {
            Button("Before").onTap { }.id("before")
            VStack(spacing: 3, alignment: .center) {
                for t, i in names {
                    Choice(title: t, selected: chosen == i)
                        .onTap { chosen = i }
                        .disabled(off == i)
                        .id(t)
                }
                if shown {
                    Choice(title: "None", selected: chosen == 9).onTap { chosen = 9 }.id("None")
                }
            }
            Button("After").onTap { }.id("after")
            Rectangle().frame(height: tall)
        }.fillWidth()
    }.id("page")
}
"#;

fn set(page: &mut Page, name: &str, value: &str) {
    let slot = page.view.slot(name).unwrap();
    page.view.set(slot, json::read(value.as_bytes(), 1 << 16, 8, false).unwrap());
    page.update();
}

fn keys(page: &mut Page, names: &str) -> String {
    let after = |name: &str| {
        let taken = page.key(name);
        if taken == Taken::Used { page.focus() } else { format!("{taken:?}") }
    };
    names.split(' ').map(after).collect::<Vec<_>>().join(" ")
}

fn click(page: &mut Page, id: &str) {
    let time = page.now;
    let c = page.view.corners(page.id(id), time).unwrap();
    let (x, y) = ((c[0].0 + c[2].0) / 2.0, (c[0].1 + c[2].1) / 2.0);
    let flags = page.view.pointer(&Pointer { action: DOWN, clicks: 1, x, y, time, ..Pointer::default() }).flags;
    page.give_keyboard(flags);
    page.view.pointer(&Pointer { action: UP, clicks: 1, x, y, time, ..Pointer::default() });
    page.update();
}

fn places(page: &Page) -> Vec<(String, u64, u64)> {
    let said = page.view.spoken().unwrap().entries();
    said.iter().filter(|s| s.role == Role::RadioButton).map(|s| (s.label.to_string(), s.place, s.places)).collect()
}

fn listed(said: &[(&str, u64, u64)]) -> Vec<(String, u64, u64)> {
    said.iter().map(|&(name, place, places)| (name.into(), place, places)).collect()
}

fn stack(body: &str) -> Page {
    let source = format!(
        r#"component Page {{
    state chosen = 0
    state log: [string] = []
    state name = ""
    state level = 0.5
    {body}
}}"#
    );
    Page::open(&source, SIZE)
}

#[test]
fn tab_stops_once_at_the_chosen_button() {
    let mut page = Page::open(PRIVACY, SIZE);
    assert_eq!(keys(&mut page, "tab tab tab tab"), "before Contacts after LeavesForward");
    page.view.focus(To::Nothing);
    page.view.focus(To::Last);
    page.update();
    assert_eq!(keys(&mut page, "shift+tab shift+tab shift+tab"), "Contacts before LeavesBack");
    set(&mut page, "chosen", "5");
    page.view.focus(To::First);
    assert_eq!(keys(&mut page, "tab tab"), "Everybody after");
    assert_eq!(keys(&mut page, "shift+tab"), "Everybody");
}

#[test]
fn the_arrows_go_through_the_group_and_choose_nothing() {
    let mut page = Page::open(PRIVACY, SIZE);
    set(&mut page, "tall", "3000");
    assert_eq!(
        keys(&mut page, "tab tab down right left up up"),
        "before Contacts Nobody None Nobody Contacts Everybody"
    );
    assert_eq!(page.get("chosen"), "1");
    page.took();
    assert_eq!(keys(&mut page, "up left"), "Everybody Everybody");
    assert_eq!(keys(&mut page, "down down down down right"), "Contacts Nobody None None None");
    assert_eq!((page.took(), page.get("offset")), (Vec::new(), "0".into()), "nothing scrolls");
    assert_eq!(keys(&mut page, "space"), "None");
    assert_eq!(page.get("chosen"), "9");
    assert_eq!(keys(&mut page, "up return"), "Nobody Nobody");
    assert_eq!(page.get("chosen"), "2");
}

#[test]
fn tab_leaves_the_group_from_any_button_and_comes_back_to_the_chosen_one() {
    let mut page = Page::open(PRIVACY, SIZE);
    assert_eq!(keys(&mut page, "tab tab up tab"), "before Contacts Everybody after");
    assert_eq!(keys(&mut page, "shift+tab down down shift+tab"), "Contacts Nobody None before");
    assert_eq!(keys(&mut page, "tab"), "Contacts");
}

#[test]
fn an_arrow_brings_a_button_into_sight() {
    let mut page = Page::open(PRIVACY, (400.0, 120.0));
    assert_eq!(keys(&mut page, "tab tab down down"), "before Contacts Nobody None");
    assert_ne!(page.get("offset"), "0");
}

#[test]
fn a_disabled_button_is_passed_and_still_counted() {
    let mut page = Page::open(PRIVACY, SIZE);
    set(&mut page, "off", "1");
    assert_eq!(keys(&mut page, "tab tab down up"), "before Everybody Nobody Everybody");
    assert_eq!(places(&page), listed(&[("Everybody", 1, 4), ("Contacts", 2, 4), ("Nobody", 3, 4), ("None", 4, 4)]));
    set(&mut page, "off", "0");
    assert_eq!(page.focus(), "Everybody");
    assert_eq!(keys(&mut page, "up down"), "Everybody Contacts");
}

#[test]
fn tab_enters_a_group_at_a_button_that_is_focusable() {
    let source = PRIVACY.replace(".disabled(off == i)", ".focusable(off != i && off != 7)");
    let mut page = Page::open(&source, SIZE);
    set(&mut page, "off", "1");
    assert_eq!(keys(&mut page, "tab tab down tab"), "before Everybody Contacts after");
    assert_eq!(keys(&mut page, "shift+tab shift+tab"), "Everybody before");
    set(&mut page, "off", "0");
    assert_eq!(keys(&mut page, "tab up tab"), "Contacts Everybody after");
    set(&mut page, "off", "7");
    assert_eq!(keys(&mut page, "shift+tab shift+tab"), "None before", "the last one is all that is left");
    set(&mut page, "shown", "false");
    assert_eq!(keys(&mut page, "tab shift+tab"), "after before", "no button is left");
    let inside = |page: &Page| page.view.stops().iter().map(|s| s.id).any(|id| id == page.id("Contacts"));
    assert!(inside(&page), "the page itself comes in at the chosen one");
}

#[test]
fn the_focus_stays_in_the_group_when_its_button_goes() {
    let mut page = Page::open(PRIVACY, SIZE);
    set(&mut page, "chosen", "0");
    keys(&mut page, "tab tab down");
    assert_eq!(page.focus(), "Contacts");
    set(&mut page, "names", r#"["Everybody", "Nobody"]"#);
    assert_eq!(page.focus(), "Nobody");
    set(&mut page, "names", r#"["Everybody", "Friends", "Nobody"]"#);
    assert_eq!(keys(&mut page, "up down down"), "Friends Nobody None");
    set(&mut page, "shown", "false");
    assert_eq!(page.focus(), "Nobody");
    set(&mut page, "names", r#"["Everybody"]"#);
    assert_eq!(page.focus(), "Everybody");
    set(&mut page, "names", "[]");
    assert_eq!(page.focus(), "after");
}

fn sections(first: &str, second: &str) -> Page {
    let radio = |id: &str| {
        let condition = id.strip_suffix('?').map_or(String::new(), |id| format!("if chosen != 7 && !{id}_gone "));
        let id = id.trim_end_matches('?');
        let button = format!(r#"RadioButton(on, "{id}").onChange {{ }}.id("{id}")"#);
        if condition.is_empty() { format!("{button}\n") } else { format!("{condition}{{ {button} }}\n") }
    };
    let section = |ids: &str| ids.split(' ').map(radio).collect::<String>();
    stack(&format!(
        r#"state on = ""
    state shown = true
    state a_gone = false
    state b_gone = false
    VStack(spacing: 8, alignment: .center) {{
        VStack(spacing: 8, alignment: .center) {{ {} }}
        Button("Save").onTap {{ }}.id("save")
        if shown {{ VStack(spacing: 8, alignment: .center) {{ {} }} }}
        Button("After").onTap {{ }}.id("after")
    }}"#,
        section(first),
        section(second)
    ))
}

fn focus_on(page: &mut Page, id: &str) {
    page.view.focus(To::Item(page.id(id), loom_page::view::WHOLE));
    page.update();
    assert_eq!(page.focus(), id);
}

#[test]
fn the_focus_goes_to_no_other_group_when_its_own_goes() {
    let mut page = sections("lone", "a b");
    focus_on(&mut page, "b");
    set(&mut page, "shown", "false");
    assert_eq!(page.focus(), "after");
}

#[test]
fn the_focus_stays_with_the_last_of_its_group_beside_a_section_with_one() {
    let mut page = sections("a? b", "lone");
    set(&mut page, "on", "\"lone\"");
    focus_on(&mut page, "a");
    set(&mut page, "a_gone", "true");
    assert_eq!(page.focus(), "b");
}

#[test]
fn the_group_of_the_focus_is_the_one_it_has_become() {
    let mut page = sections("a? b?", "lone");
    set(&mut page, "a_gone", "true");
    focus_on(&mut page, "b");
    set(&mut page, "a_gone", "false");
    set(&mut page, "b_gone", "true");
    assert_eq!(page.focus(), "a");
}

#[test]
fn tab_enters_the_group_after_a_click_on_a_disabled_button() {
    let mut page = Page::open(PRIVACY, SIZE);
    set(&mut page, "off", "2");
    set(&mut page, "chosen", "9");
    click(&mut page, "Nobody");
    assert_eq!(keys(&mut page, "tab tab"), "None after");
    set(&mut page, "chosen", "0");
    page.view.focus(To::Nothing);
    click(&mut page, "Nobody");
    assert_eq!(keys(&mut page, "shift+tab shift+tab"), "Everybody before");
}

#[test]
fn the_places_follow_the_group() {
    let mut page = Page::open(PRIVACY, SIZE);
    assert_eq!(places(&page)[1], ("Contacts".into(), 2, 4));
    set(&mut page, "shown", "false");
    assert_eq!(places(&page), listed(&[("Everybody", 1, 3), ("Contacts", 2, 3), ("Nobody", 3, 3)]));
    assert!(page.view.spoken_from_nothing().iter().any(|s| (s.place, s.places) == (2, 3)));
    set(&mut page, "names", r#"["Nobody"]"#);
    assert_eq!(places(&page), listed(&[("Nobody", 0, 0)]));
}

#[test]
fn a_group_is_the_nearest_stack_with_another_radio_button() {
    let radio = |name: &str| format!("HStack {{ RadioButton(false, true).onChange {{ }}.id(\"{name}\") }}\n");
    let section = |names: &str| format!("VStack {{ {} }}\n", names.split(' ').map(radio).collect::<String>());
    let mut page = stack(&format!("VStack {{ {}{}{}{} }}", section("a b"), section("c"), radio("d"), section("e f")));
    let stops = |page: &mut Page| keys(page, "tab tab tab tab");
    assert_eq!(stops(&mut page), "a c e LeavesForward");
    page.view.focus(To::Item(page.id("c"), loom_page::view::WHOLE));
    assert_eq!(keys(&mut page, "down up"), "d c");
    let numbers: Vec<(u64, u64)> = places(&page).iter().map(|p| (p.1, p.2)).collect();
    assert_eq!(numbers, [(1, 2), (2, 2), (1, 2), (2, 2), (1, 2), (2, 2)]);
}

#[test]
fn a_button_alone_keeps_the_arrows_for_the_page() {
    let mut page = stack(r#"VStack { RadioButton(false, true).onChange { }.id("a") Button("B").onTap { }.id("b") }"#);
    assert_eq!(keys(&mut page, "tab down tab"), "a Unused b");
}

#[test]
fn radio_buttons_without_a_stack_around_them_are_a_group_too() {
    let mut page =
        stack(r#"RadioButton(false, true).onChange { }.id("a") RadioButton(true, true).onChange { }.id("b")"#);
    assert_eq!(keys(&mut page, "tab up tab"), "b a LeavesForward");
}

#[test]
fn a_view_with_the_role_is_a_radio_button() {
    let mut page = stack(
        r#"HStack(spacing: 8) {
        for i in range(3) {
            Text("T\(i)")
                .onTap { chosen = i }
                .accessibility("T\(i)", role: .radioButton, selected: chosen == i)
                .id("t\(i)")
        }
        Text("no").onTap { }.accessibility(role: chosen == 7 ? .radioButton : .button).id("no")
    }"#,
    );
    assert_eq!(keys(&mut page, "tab right right right space tab"), "t0 t1 t2 t2 t2 no");
    set(&mut page, "chosen", "7");
    page.view.focus(To::First);
    assert_eq!(keys(&mut page, "right right right"), "t1 t2 no");
}

#[test]
fn tab_enters_at_the_button_that_says_it_is_on() {
    let radio = |value: bool| format!("RadioButton({value}, true).onChange {{ }}");
    let toggle = |value: bool| format!("Toggle({value}).onChange {{ }}");
    let row = |value: bool| format!("HStack {{ RadioButton({value}, true) }}.onTap {{ }}");
    for (view, more, is_on) in [
        (radio(true), "", true),
        (radio(false), ".accessibility(value: \"Large\")", false),
        (toggle(true), ".accessibility(role: .radioButton)", false),
        (row(false), ".accessibility(selected: true)", true),
    ] {
        let mut page =
            stack(&format!("VStack {{ RadioButton(false, true).onChange {{ }}.id(\"a\")\n{view}{more}.id(\"b\") }}"));
        let b = page.id("b");
        let said = page.view.spoken().unwrap().entries().iter().find(|s| s.id == b).unwrap().flags & SELECTED != 0;
        let enters = keys(&mut page, "tab") == "b";
        assert_eq!((said, enters), (is_on, is_on), "{view}{more}");
    }
    let mut page = stack(&format!(
        "VStack {{ {}.id(\"a\")\n{}.accessibility(value: \"Large\").id(\"b\") }}",
        row(true),
        row(false)
    ));
    assert_eq!(keys(&mut page, "tab"), "a", "a text says nothing about the button");
}

#[test]
fn an_empty_text_with_the_role_is_none() {
    let mut page = stack(
        r#"VStack(spacing: 8, alignment: .center) {
        for i in range(3) {
            VStack(spacing: 8, alignment: .center) {
                RadioButton(false, true).onChange { }.id("r\(i)")
                Text(name).accessibility(role: .radioButton, selected: true)
            }
        }
    }"#,
    );
    assert_eq!(keys(&mut page, "tab down down tab"), "r0 r1 r2 LeavesForward");
    assert_eq!(places(&page).iter().map(|p| p.2).collect::<Vec<_>>(), [3; 3]);
    set(&mut page, "name", "\"Other\"");
    page.view.focus(To::First);
    page.update();
    assert_eq!(keys(&mut page, "down tab tab"), "r0 r1 r2");
    assert_eq!(places(&page).iter().map(|p| p.2).collect::<Vec<_>>(), [2; 6]);
}

#[test]
fn a_field_and_a_slider_in_the_stack_keep_their_own_stops_and_arrows() {
    let mut page = stack(
        r#"VStack(spacing: 8, alignment: .center) {
        RadioButton(chosen, 0).onChange { chosen = 0 }.id("a")
        TextField($name, placeholder: "Name").frame(width: 90, height: 22).id("field")
        RadioButton(chosen, 1).onChange { chosen = 1 }.id("b")
        Slider($level).id("slider")
        RadioButton(chosen, 2).onChange { chosen = 2 }.id("c")
    }"#,
    );
    assert_eq!(keys(&mut page, "tab down down up tab"), "a b c b slider");
    let level = page.get("level");
    assert_eq!(keys(&mut page, "up"), "slider");
    assert_ne!(page.get("level"), level);
    assert_eq!(keys(&mut page, "tab"), "LeavesForward");
    page.view.focus(To::Last);
    page.update();
    assert_eq!(keys(&mut page, "shift+tab shift+tab shift+tab"), "field a LeavesBack");
    set(&mut page, "chosen", "2");
    page.view.focus(To::First);
    page.update();
    assert_eq!(page.focus(), "field");
    assert_eq!(keys(&mut page, "tab tab tab"), "slider c LeavesForward");
}

#[test]
fn the_page_hears_no_arrow_that_the_group_uses() {
    let body = r#"VStack(spacing: 8, alignment: .center) {
        VStack(spacing: 8, alignment: .center) {
            RadioButton(true, true).onChange { }.id("a")
            RadioButton(false, true).onChange { }.id("b")
        }
        Button("C").onTap { }.id("c")
    }
    .onKey("Up") { log.append("up") }
    .onKey("Down") { log.append("down") }
    .onKey("Left") { log.append("left") }
    .onKey("Right") { log.append("right") }
    .onKey("Home") { log.append("home") }"#;
    let mut page = stack(body);
    keys(&mut page, "tab up down down left right home tab");
    assert_eq!(page.get("log"), r#"["home"]"#);
    keys(&mut page, "down");
    assert_eq!(page.get("log"), r#"["home" "down"]"#);
}

#[test]
fn an_arrow_with_a_modifier_stays_the_page_s() {
    let mut page = Page::open(PRIVACY, SIZE);
    assert_eq!(keys(&mut page, "tab tab ctrl+down shift+up"), "before Contacts Unused Unused");
    assert_eq!(page.focus(), "Contacts");
}

#[test]
fn left_and_right_turn_around_with_the_page() {
    let body = r#"HStack(spacing: 8) { for i in range(3) { RadioButton(i, 0).onChange { }.id("r\(i)") } }"#;
    let mut page = stack(body);
    page.view.set_theme(loom_page::look::Theme { right_to_left: true, ..Default::default() });
    page.update();
    assert_eq!(keys(&mut page, "tab left left right down up"), "r0 r1 r2 r1 r2 r1");
}

#[test]
fn a_click_on_another_button_and_then_tab() {
    let mut page = Page::open(PRIVACY, SIZE);
    click(&mut page, "Nobody");
    assert_eq!((page.focus(), page.get("chosen")), ("Nobody".into(), "2".into()));
    assert_eq!(keys(&mut page, "tab shift+tab up"), "after Nobody Contacts");
    click(&mut page, "Everybody");
    assert_eq!(keys(&mut page, "down shift+tab"), "Contacts before");
}

#[test]
fn the_page_can_focus_any_button_or_a_part_of_the_group() {
    let body = r#"VStack(spacing: 8, alignment: .center) {
        VStack(spacing: 8, alignment: .center) {
            RadioButton(false, true).onChange { }.id("a")
            Text("A")
        }.id("first")
        VStack(spacing: 8, alignment: .center) {
            RadioButton(true, true).onChange { }.id("b")
            Text("B")
        }.id("second")
    }.id("all")"#;
    let mut page = stack(body);
    for (id, focused) in [("a", "a"), ("first", "a"), ("second", "b"), ("all", "b")] {
        page.view.focus(To::Item(page.id(id), loom_page::view::WHOLE));
        page.update();
        assert_eq!(page.focus(), focused);
    }
}

#[test]
fn a_radio_button_in_a_list_belongs_to_the_list() {
    let body = |rows: usize, chosen: usize| {
        format!(
            r#"VStack(spacing: 8, alignment: .center) {{
        RadioButton(false, true).onChange {{ }}.id("above")
        ScrollView {{
            List {{
                for i in range({rows}) {{
                    HStack(spacing: 8) {{
                        RadioButton(i, {chosen})
                        Text("L\(i)")
                    }}.frame(height: 40).onTap {{ log.append("\(i)") }}.id("r\(i)")
                }}
            }}
        }}.frame(height: 200)
    }}"#
        )
    };
    let mut page = stack(&body(30, 3));
    assert_eq!(keys(&mut page, "tab down tab up up tab"), "above above r3 r2 r1 LeavesForward");
    page.view.focus(To::Last);
    page.update();
    assert_eq!(page.focus(), "r1", "a list keeps the row it had last");
    let above = page.view.spoken().unwrap().entries().iter().find(|s| s.role == Role::RadioButton).unwrap();
    assert_eq!((above.place, above.places), (0, 0));
    let mut page = stack(&body(1000, 700));
    assert_eq!(keys(&mut page, "tab tab down"), "above r0 r1", "the chosen row isn't built");
}

#[test]
fn a_list_starts_at_its_chosen_radio_button() {
    let list = |list: &str, row: &str| {
        stack(&format!(
            r#"VStack(spacing: 8, alignment: .center) {{
        Button("B").onTap {{ }}.id("b")
        ScrollView {{ {list} {{ for i in range(9) {{ {row} }} }} }}.frame(height: 200)
    }}"#
        ))
    };
    let role = r#"Text("L\(i)").frame(width: 50, height: 40).onTap { }.accessibility("T", role: .radioButton, selected: i == 4).id("r\(i)")"#;
    let own = r#"HStack(spacing: 8) { RadioButton(i, 4).onChange { }.id("r\(i)") Text("L") }.frame(height: 40)"#;
    for (kind, row) in [("List", role), ("List(spacing: 8, columns: 3)", role), ("List", own)] {
        assert_eq!(keys(&mut list(kind, row), "tab tab"), "b r4", "{kind}");
    }
}

#[test]
fn a_movable_radio_button_moves_with_the_modifiers_and_goes_on_without() {
    let body = r#"state rows = [1, 2, 3]
    VStack(spacing: 8, alignment: .center) {
        for r in rows {
            HStack(spacing: 8) {
                RadioButton(chosen, r)
                Text("R\(r)")
            }.frame(height: 40).onTap { chosen = r }.id("r\(r)")
        }
        .onMove { e =>
            rows.move(
                from: rows.findIndex(item => item == e.key),
                before: e.before == nil ? rows.count() : rows.findIndex(item => item == e.before)
            )
        }
    }"#;
    let mut page = stack(body);
    assert_eq!(keys(&mut page, "tab down option+shift+down"), "r1 r2 r2");
    assert_eq!(page.get("rows"), "[1 3 2]");
    assert_eq!(keys(&mut page, "down up up"), "r2 r3 r1");
    assert_eq!(page.get("rows"), "[1 3 2]");
    assert_eq!(places(&page), listed(&[("R1", 1, 3), ("R3", 2, 3), ("R2", 3, 3)]));
    page.send("option+shift+down", 0, true, false);
    page.send("down", 0, true, false);
    page.update();
    assert_eq!((page.get("rows"), page.focus()), ("[3 1 2]".into(), "r2".into()), "the arrow waits for the move");
}

#[test]
fn a_group_says_which_button_is_chosen_and_that_each_can_have_the_focus() {
    let mut page = Page::open(PRIVACY, SIZE);
    let flags = |page: &Page, flag| {
        let all = page.view.spoken().unwrap().entries().iter();
        all.filter(|s| s.role == Role::RadioButton).map(|s| s.flags & flag != 0).collect::<Vec<_>>()
    };
    assert_eq!(flags(&page, SELECTED), [false, true, false, false]);
    assert_eq!(flags(&page, FOCUSABLE), [true; 4]);
    let slot = page.view.slot("chosen").unwrap();
    page.view.set(slot, Value::Int(2));
    page.update();
    assert_eq!(flags(&page, SELECTED), [false, false, true, false]);
    assert_eq!(places(&page)[2], ("Nobody".into(), 3, 4));
}
