use loom_page::keys::Taken;
use loom_page::look::Theme;
use loom_page::pointer::{DOWN, MOVE, Pointer};
use loom_page::view::{Act, Event, Role, Spoken, To, WHOLE};
use loom_page::{Value, json};

use crate::page::Page;
use crate::spoken::{Random, setting};

const SIZE: (f64, f64) = (300.0, 400.0);
const UP: &str = "option+shift+up";
const DOWN_KEY: &str = "option+shift+down";
const LEFT: &str = "option+shift+left";
const RIGHT: &str = "option+shift+right";
const VERTICAL: &str = "Press Alt+Shift+Up or Alt+Shift+Down to move it";
const HORIZONTAL: &str = "Press Alt+Shift+Left or Alt+Shift+Right to move it";

fn page(rows: &str) -> Page {
    let source = format!(
        "import ui\nstate rows = [1, 2, 3, 4, 5]\nstate locked = 0\nstate off = false\nstate log = []\n{rows}\non key(name, modifiers) {{ log.append(\"key \" + name); ui.pass() }}\n"
    );
    Page::open(&source, SIZE)
}

fn list(row: &str) -> Page {
    page(&format!(
        "ScrollView {{ List(spacing: 0) {{ for r in rows key r {{ {row} }}.onMove {{ log.append(\"\\(from)-\\(to)\"); rows.move(from: from, to: to) }} }}.disabled(off) }}"
    ))
}

const ROW: &str = "Text(\"row \\(r)\").frame(width: 300, height: 40).onTap {}.id(\"r\\(r)\").moveDisabled(r == locked)";

fn focus_on(page: &mut Page, name: &str) {
    let id = page.id(name);
    assert_ne!(page.view.focus(To::Item(id, WHOLE)), 0);
    page.update();
}

fn set(page: &mut Page, name: &str, value: &str) {
    let slot = page.view.slot(name).unwrap();
    page.view.set(slot, json::read(value.as_bytes(), 1 << 16, 8, false).unwrap());
    page.update();
}

fn order(page: &Page) -> Vec<i64> {
    let slot = page.view.slot("rows").unwrap();
    page.view.slots()[slot].as_list().unwrap().iter().map(|v| v.as_int().unwrap()).collect()
}

fn said(page: &Page, name: &str) -> Spoken {
    let id = page.id(name);
    page.view.spoken().unwrap().entries().iter().find(|s| s.id == id && s.part == WHOLE).unwrap().clone()
}

fn actions(page: &Page, name: &str) -> Vec<String> {
    said(page, name).actions.iter().map(|a| a.to_string()).collect()
}

fn act(page: &mut Page, name: &str, action: &str) {
    let said = said(page, name);
    let index = said.actions.iter().position(|a| &**a == action).unwrap_or_else(|| panic!("no {action} in {said:?}"));
    page.view.act(said.id, said.part, Act::Other(index as u32));
    page.update();
}

#[test]
fn alt_shift_and_an_arrow_move_the_focused_row_by_one_place() {
    let mut page = list(ROW);
    focus_on(&mut page, "r2");
    assert_eq!(page.key(DOWN_KEY), Taken::Used);
    assert_eq!((order(&page), page.focus()), (vec![1, 3, 2, 4, 5], "r2".into()));
    page.key(DOWN_KEY);
    assert_eq!((order(&page), page.focus()), (vec![1, 3, 4, 2, 5], "r2".into()));
    page.key(UP);
    assert_eq!((order(&page), page.focus()), (vec![1, 3, 2, 4, 5], "r2".into()));
    assert_eq!(page.get("log"), r#"["1-2" "2-3" "3-2"]"#);
    page.key("down");
    assert_eq!(page.focus(), "r4");
}

#[test]
fn a_row_at_the_end_of_its_list_stays_and_the_page_isn_t_asked() {
    let mut page = list(ROW);
    focus_on(&mut page, "r1");
    assert_eq!(page.key(UP), Taken::Used);
    focus_on(&mut page, "r5");
    assert_eq!(page.key(DOWN_KEY), Taken::Used);
    assert_eq!((order(&page), page.get("log")), (vec![1, 2, 3, 4, 5], "[]".into()));
}

#[test]
fn a_row_that_can_t_move_stays_and_no_row_passes_it() {
    let mut page = list(ROW);
    set(&mut page, "locked", "3");
    for (name, key) in [("r3", UP), ("r3", DOWN_KEY), ("r2", DOWN_KEY), ("r4", UP)] {
        focus_on(&mut page, name);
        assert_eq!(page.key(key), Taken::Used, "{name} {key}");
        assert_eq!((order(&page), page.get("log")), (vec![1, 2, 3, 4, 5], "[]".into()), "{name} {key}");
    }
    page.key(DOWN_KEY);
    assert_eq!(order(&page), [1, 2, 3, 5, 4]);
}

#[test]
fn the_page_gets_the_keys_that_move_no_row() {
    let mut page = list(ROW);
    focus_on(&mut page, "r2");
    for (key, name) in [(LEFT, "left"), (RIGHT, "right"), ("option+down", "down"), ("shift+down", "down")] {
        set(&mut page, "log", "[]");
        page.key(key);
        assert_eq!(page.get("log"), format!("[\"key {name}\"]"), "{key}");
    }
    for key in ["ctrl+option+shift+down", "cmd+option+shift+down", "option+shift+home"] {
        set(&mut page, "log", "[]");
        page.key(key);
        assert!(page.get("log").starts_with("[\"key "), "{key}");
    }
    page.view.focus(To::Nothing);
    page.update();
    set(&mut page, "log", "[]");
    page.key(DOWN_KEY);
    assert_eq!((order(&page), page.get("log")), (vec![1, 2, 3, 4, 5], r#"["key down"]"#.into()));
}

#[test]
fn a_loop_without_on_move_leaves_the_keys_to_the_page() {
    let source = "ScrollView { List { for r in rows key r { Text(\"\\(r)\").onTap {}.id(\"r\\(r)\") } } }";
    let mut page = page(source);
    focus_on(&mut page, "r2");
    page.key(DOWN_KEY);
    assert_eq!((page.get("log"), page.focus()), (r#"["key down"]"#.into(), "r2".into()));
}

#[test]
fn a_disabled_list_keeps_its_rows() {
    let mut page = list(ROW);
    focus_on(&mut page, "r2");
    set(&mut page, "off", "true");
    page.key(DOWN_KEY);
    assert_eq!((order(&page), page.get("log")), (vec![1, 2, 3, 4, 5], r#"["key down"]"#.into()));
    assert_eq!((actions(&page, "r2").len(), &*said(&page, "r2").help), (0, ""));
    page.view.act(page.id("r2"), WHOLE, Act::Other(0));
    page.update();
    assert_eq!(order(&page), [1, 2, 3, 4, 5]);
}

fn across(container: &str, close: &str) -> Page {
    page(&format!(
        "{container} for r in rows key r {{ Text(\"\\(r)\").frame(width: 40, height: 40).onTap {{}}.id(\"r\\(r)\") }}.onMove {{ rows.move(from: from, to: to) }} {close}"
    ))
}

#[test]
fn rows_across_move_with_left_and_right() {
    for (open, close) in [
        ("HStack {", "}"),
        ("ScrollView(.horizontal) { List(.horizontal) {", "} }"),
        ("ScrollView(.horizontal) { HStack {", "} }"),
        ("ScrollView(.horizontal) {", "}"),
    ] {
        let mut page = across(open, close);
        focus_on(&mut page, "r2");
        assert_eq!(page.key(RIGHT), Taken::Used, "{open}");
        assert_eq!((order(&page), page.focus()), (vec![1, 3, 2, 4, 5], "r2".into()), "{open}");
        page.key(LEFT);
        page.key(LEFT);
        page.key(LEFT);
        page.key(DOWN_KEY);
        assert_eq!((order(&page), page.focus()), (vec![2, 1, 3, 4, 5], "r2".into()), "{open}");
        assert_eq!(page.get("log"), r#"["key down"]"#, "{open}");
        assert_eq!(actions(&page, "r1"), ["Move earlier", "Move later"], "{open}");
        assert_eq!(&*said(&page, "r1").help, HORIZONTAL, "{open}");
        act(&mut page, "r1", "Move later");
        assert_eq!(order(&page), [2, 3, 1, 4, 5], "{open}");
    }
}

#[test]
fn left_and_right_follow_the_screen_from_right_to_left() {
    let mut page = across("ScrollView(.horizontal) { List(.horizontal) {", "} }");
    page.view.set_theme(Theme { right_to_left: true, screen_reader: true, ..Theme::default() });
    page.update();
    focus_on(&mut page, "r2");
    page.key(LEFT);
    assert_eq!(order(&page), [1, 3, 2, 4, 5]);
    page.key(RIGHT);
    page.key(RIGHT);
    assert_eq!(order(&page), [2, 1, 3, 4, 5]);
    assert_eq!(actions(&page, "r2"), ["Move later"]);
}

#[test]
fn a_grid_moves_no_row_yet() {
    let mut page = across("LazyGrid(columns: 3) {", "}");
    focus_on(&mut page, "r2");
    for key in [LEFT, RIGHT, UP, DOWN_KEY] {
        page.key(key);
    }
    assert_eq!(order(&page), [1, 2, 3, 4, 5]);
    assert_eq!(actions(&page, "r2"), [""; 0]);
}

#[test]
fn each_key_moves_the_nearest_row_that_goes_its_way() {
    let mut page = page(
        r#"state inner = [1, 2, 3]
VStack { for r in rows key r { HStack { for i in inner key i { Text("\(r)\(i)").onTap {}.id("c\(r)\(i)") }.onMove { inner.move(from: from, to: to) } } }.onMove { rows.move(from: from, to: to) } }"#,
    );
    focus_on(&mut page, "c22");
    page.key(RIGHT);
    assert_eq!((order(&page), page.get("inner")), (vec![1, 2, 3, 4, 5], "[1 3 2]".into()));
    page.key(DOWN_KEY);
    assert_eq!((order(&page), page.get("inner")), (vec![1, 3, 2, 4, 5], "[1 3 2]".into()));
    assert_eq!(page.focus(), "c22");
}

#[test]
fn a_row_that_draws_nothing_is_passed_with_the_one_beyond() {
    let mut page = list("if r != 3 { Text(\"\\(r)\").onTap {}.id(\"r\\(r)\") }");
    focus_on(&mut page, "r2");
    page.key(DOWN_KEY);
    assert_eq!(order(&page), [1, 3, 4, 2, 5]);
    page.key(UP);
    assert_eq!(order(&page), [1, 3, 2, 4, 5]);
    page.key(UP);
    assert_eq!(order(&page), [2, 1, 3, 4, 5]);
    set(&mut page, "rows", "[2, 3]");
    page.key(DOWN_KEY);
    assert_eq!((order(&page), actions(&page, "r2")), (vec![2, 3], Vec::new()));
}

#[test]
fn keys_pressed_before_an_update_each_move_the_row() {
    let mut page = list(ROW);
    focus_on(&mut page, "r1");
    for key in [DOWN_KEY, DOWN_KEY, "down", DOWN_KEY, DOWN_KEY, "up"] {
        assert_eq!(page.send(key, 0, true, false), Taken::Used);
    }
    page.update();
    assert_eq!((order(&page), page.focus()), (vec![2, 3, 1, 5, 4], "r5".into()));
}

#[test]
fn an_arrow_after_a_move_starts_from_the_new_place() {
    let mut page = list(ROW);
    focus_on(&mut page, "r1");
    page.send(DOWN_KEY, 0, true, false);
    page.send("down", 0, true, false);
    page.update();
    assert_eq!((order(&page), page.focus()), (vec![2, 1, 3, 4, 5], "r3".into()));
}

#[test]
fn a_move_waits_for_what_a_key_before_it_changed() {
    let mut page = list("if r != locked { Text(\"\\(r)\").onTap { locked = 3 }.id(\"r\\(r)\") }");
    focus_on(&mut page, "r1");
    for key in [DOWN_KEY, "space", DOWN_KEY] {
        page.send(key, 0, true, false);
    }
    page.update();
    assert_eq!((order(&page), page.focus()), (vec![2, 3, 4, 1, 5], "r1".into()));
    assert_eq!(page.get("log"), r#"["0-1" "1-3"]"#);
}

#[test]
fn a_held_key_goes_on_moving() {
    let mut page = list(ROW);
    focus_on(&mut page, "r1");
    page.press(DOWN_KEY);
    for _ in 0..9 {
        assert!(page.press_with(DOWN_KEY, 0, true, true));
        page.update();
    }
    assert_eq!((order(&page), page.focus()), (vec![2, 3, 4, 5, 1], "r1".into()));
    assert_eq!(page.get("log"), r#"["0-1" "1-2" "2-3" "3-4"]"#);
}

#[test]
fn no_row_moves_while_the_page_works_on_the_last_move() {
    let mut page = page(
        "import time\nVStack { for r in rows key r { Text(\"\\(r)\").onTap {}.id(\"r\\(r)\") }.onMove { await time.sleep(1); rows.move(from: from, to: to) } }",
    );
    focus_on(&mut page, "r1");
    page.key(DOWN_KEY);
    assert_eq!(page.key(DOWN_KEY), Taken::Used);
    assert_eq!(order(&page), [1, 2, 3, 4, 5]);
    page.now += 1.5;
    page.update();
    assert_eq!((order(&page), page.focus()), (vec![2, 1, 3, 4, 5], "r1".into()));
    page.key(DOWN_KEY);
    page.now += 1.5;
    page.update();
    assert_eq!(order(&page), [2, 3, 1, 4, 5]);
}

#[test]
fn a_move_the_page_leaves_undone_slides_back() {
    let mut page =
        page("VStack { for r in rows key r { Text(\"\\(r)\").onTap {}.id(\"r\\(r)\") }.onMove { log.append(from) } }");
    focus_on(&mut page, "r1");
    page.key(DOWN_KEY);
    page.key(DOWN_KEY);
    assert_eq!((order(&page), page.get("log"), page.focus()), (vec![1, 2, 3, 4, 5], "[0 0]".into(), "r1".into()));
}

#[test]
fn a_key_moves_nothing_while_a_row_is_dragged() {
    let mut page = list(ROW);
    focus_on(&mut page, "r1");
    let press = Pointer { action: DOWN, clicks: 1, x: 20.0, y: 100.0, time: page.now, ..Pointer::default() };
    page.view.pointer(&press);
    page.view.pointer(&Pointer { action: MOVE, y: 110.0, ..press });
    page.update();
    assert!(page.view.items().dragged().is_some());
    assert_eq!(page.key(DOWN_KEY), Taken::Used);
    assert!(page.view.items().dragged().is_some());
    assert_eq!((order(&page), page.get("log")), (vec![1, 2, 3, 4, 5], "[]".into()));
    page.key("escape");
    page.key(DOWN_KEY);
    assert_eq!(order(&page).len(), 5);
}

#[test]
fn a_key_scrolls_nothing_while_a_row_is_dragged() {
    let mut page = Page::open(CHATS, SIZE);
    page.give_rows("rows", (0..1000).collect());
    focus_on(&mut page, "r1");
    let list = page.view.drawing().unwrap().entries()[0].id;
    page.view.scrolled(list, 1000.0, 1000.0);
    page.update();
    let press = Pointer { action: DOWN, clicks: 1, x: 20.0, y: 200.0, time: page.now, ..Pointer::default() };
    page.view.pointer(&press);
    page.view.pointer(&Pointer { action: MOVE, y: 210.0, ..press });
    page.update();
    assert!(page.view.items().dragged().is_some());
    page.took();
    assert_eq!(page.key(DOWN_KEY), Taken::Used);
    page.update();
    assert!(!page.took().iter().any(|e| e.starts_with("scroll")));
    page.key("escape");
    page.took();
    page.key(DOWN_KEY);
    page.update();
    assert!(page.took().iter().any(|e| e.starts_with("scroll")));
}

#[test]
fn a_control_in_a_row_moves_the_row_and_keeps_its_own_keys() {
    let mut page = page(
        r#"state on = [0, 1]
state level = 0.5
VStack { for r in rows key r { HStack { Slider($level).id("s\(r)")
Button("go") {}.id("b\(r)") } }.onMove { rows.move(from: from, to: to) } }"#,
    );
    focus_on(&mut page, "b2");
    page.key(DOWN_KEY);
    assert_eq!((order(&page), page.focus()), (vec![1, 3, 2, 4, 5], "b2".into()));
    focus_on(&mut page, "s2");
    page.key(UP);
    page.key("right");
    assert_eq!((order(&page), page.focus()), (vec![1, 2, 3, 4, 5], "s2".into()));
    assert_ne!(page.get("level"), "0.5");
}

#[test]
fn keys_typed_in_a_field_move_no_row() {
    let mut page = page(
        r#"state text = ""
VStack { for r in rows key r { TextField($text).id("f\(r)") }.onMove { rows.move(from: from, to: to) } }"#,
    );
    let id = page.id("f2");
    page.view.focus(To::Item(id, WHOLE));
    page.update();
    page.keyboard = id;
    page.key(DOWN_KEY);
    assert_eq!(order(&page), [1, 2, 3, 4, 5]);
}

const CHATS: &str = r#"
state rows = []
ScrollView {
    List(spacing: 0) { for r in rows key r { Text("row \(r)").frame(width: 300, height: 40).onTap {}.id("r\(r)") }.onMove { emit("moved", from, to) } }
}.frame(height: 320).id("list")
"#;

fn answer(page: &mut Page) {
    let mut moves = Vec::new();
    while let Some(event) = page.view.next_event() {
        match event {
            Event::Named { args, .. } => moves.push((args[0].as_int().unwrap() as usize, args[1].as_int().unwrap())),
            Event::Scroll { id, to, .. } => _ = page.view.scrolled(id, to, to),
            event => panic!("{event:?}"),
        }
    }
    for (from, to) in moves {
        let row = page.rows()[from];
        page.edit_rows(from, 1, &[]);
        page.edit_rows(to as usize, 0, &[row]);
    }
}

fn is_in_view(page: &Page, name: &str) -> bool {
    let drawing = page.view.drawing().unwrap();
    let item = drawing.entries().iter().find(|e| &*drawing.look(e).name == name).unwrap().item;
    let (start, length, room) = page.view.layout().unwrap().place_in_scroll(item, false).unwrap();
    start >= -0.5 && start + length <= room + 0.5
}

#[test]
fn a_long_list_follows_the_row_that_the_keys_move() {
    let mut page = Page::open(CHATS, SIZE);
    page.give_rows("rows", (0..1000).collect());
    focus_on(&mut page, "r0");
    for at in 1..60 {
        assert!(page.press_with(DOWN_KEY, 0, true, at > 1));
        answer(&mut page);
        page.update();
        assert_eq!((page.rows()[at], page.focus()), (0, "r0".into()));
        assert!(is_in_view(&page, "r0"), "{at}");
    }
    let scroll = page.id("list");
    page.view.scrolled(scroll, 30_000.0, 30_000.0);
    page.update();
    page.took();
    assert!(!is_in_view(&page, "r0"));
    page.press_with(UP, 0, true, false);
    answer(&mut page);
    page.update();
    assert_eq!((page.rows()[58], page.focus()), (0, "r0".into()));
    assert!(is_in_view(&page, "r0"));
}

#[test]
fn a_list_follows_the_row_that_a_reader_moves() {
    let mut page = Page::open(CHATS, SIZE);
    page.give_rows("rows", (0..1000).collect());
    for at in 9..30 {
        assert_eq!(actions(&page, "r9"), ["Move up", "Move down"]);
        page.view.act(page.id("r9"), WHOLE, Act::Other(1));
        answer(&mut page);
        page.update();
        assert_eq!(page.rows()[at + 1], 9);
        assert!(is_in_view(&page, "r9"), "{at}");
    }
}

#[test]
fn a_reader_moves_the_row_it_means_when_the_list_has_just_changed() {
    let mut page = Page::open(CHATS, SIZE);
    page.give_rows("rows", (0..1000).collect());
    let id = page.id("r3");
    page.edit_rows(0, 0, &[2000, 2001]);
    page.view.act(id, WHOLE, Act::Other(1));
    answer(&mut page);
    page.update();
    assert_eq!(page.rows()[..8], [2000, 2001, 0, 1, 2, 4, 3, 5]);
}

#[test]
fn a_reader_is_told_where_a_row_can_go() {
    let mut page = list(ROW);
    assert_eq!(actions(&page, "r1"), ["Move down"]);
    assert_eq!(actions(&page, "r3"), ["Move up", "Move down"]);
    assert_eq!(actions(&page, "r5"), ["Move up"]);
    assert_eq!((said(&page, "r1").role, &*said(&page, "r1").help), (Role::Row, VERTICAL));
    set(&mut page, "locked", "3");
    assert_eq!(actions(&page, "r2"), ["Move up"]);
    assert_eq!(actions(&page, "r4"), ["Move down"]);
    assert_eq!((actions(&page, "r3").len(), &*said(&page, "r3").help), (0, ""));
    act(&mut page, "r2", "Move up");
    assert_eq!(order(&page), [2, 1, 3, 4, 5]);
    assert_eq!((actions(&page, "r2"), actions(&page, "r1")), (vec!["Move down".into()], vec!["Move up".into()]));
    page.view.act(page.id("r2"), WHOLE, Act::Other(1));
    page.update();
    assert_eq!(order(&page), [2, 1, 3, 4, 5]);
}

#[test]
fn a_row_with_one_place_to_go_keeps_its_help() {
    let mut page = list(ROW);
    set(&mut page, "rows", "[1, 2]");
    assert_eq!((&*said(&page, "r1").help, &*said(&page, "r2").help), (VERTICAL, VERTICAL));
    set(&mut page, "rows", "[1]");
    assert_eq!((&*said(&page, "r1").help, actions(&page, "r1").len()), ("", 0));
}

#[test]
fn moves_come_after_a_row_s_own_actions_and_its_swipes() {
    let mut page = list(
        "Text(\"\\(r)\").onTap {}.id(\"r\\(r)\").accessibilityAction(\"Pin\").onAccessibilityAction { log.append(\"pin\") }.accessibilityHelp(\"Opens it\").reveal(leading: [], trailing: [[\"id\": \"delete\", \"title\": \"Delete\"]]) { log.append(action) }",
    );
    assert_eq!(actions(&page, "r2"), ["Pin", "Delete", "Move up", "Move down"]);
    assert_eq!(&*said(&page, "r2").help, "Opens it");
    act(&mut page, "r2", "Pin");
    act(&mut page, "r2", "Delete");
    act(&mut page, "r2", "Move down");
    assert_eq!(page.get("log"), r#"["pin" "delete" "1-2"]"#);
    assert_eq!(order(&page), [1, 3, 2, 4, 5]);
}

#[test]
fn a_row_of_a_stack_is_said_as_a_whole() {
    let row = "HStack { Text(\"name\"); Text(\"\\(r)\") }.id(\"r\\(r)\")".replace("; ", "\n");
    let stack = |tail: &str| page(&format!("VStack {{ for r in rows key r {{ {row} }}{tail} }}"));
    let plain = stack("");
    assert!(plain.view.spoken().unwrap().entries().iter().all(|s| s.id != plain.id("r2")));
    let mut moves = stack(".onMove { rows.move(from: from, to: to) }");
    let whole = said(&moves, "r2");
    assert_eq!((whole.role, &*whole.label, &*whole.value_text, &*whole.help), (Role::Group, "name", "2", ""));
    act(&mut moves, "r2", "Move down");
    assert_eq!(order(&moves), [1, 3, 2, 4, 5]);
}

#[test]
fn the_part_of_a_row_that_takes_the_focus_has_its_moves() {
    let page = list("Divider()\nText(\"head \\(r)\").id(\"h\\(r)\")\nText(\"row\").onTap {}.id(\"r\\(r)\")");
    assert_eq!((actions(&page, "h2").len(), actions(&page, "r2").len()), (0, 2));
    let page = list(
        "Rect().frame(height: 4).id(\"b\\(r)\")\nText(\"head \\(r)\").id(\"h\\(r)\")\nText(\"row\").id(\"r\\(r)\")",
    );
    assert_eq!((actions(&page, "h2").len(), actions(&page, "r2").len()), (2, 0));
    let page = list("Rect().frame(height: 4)\nImage(\"star\").accessibilityLabel(\"Star\").id(\"r\\(r)\")");
    assert_eq!((actions(&page, "r2").len(), &*said(&page, "r2").label), (2, "Star"));
}

#[test]
fn the_app_gives_the_names_in_its_language() {
    let mut page = list(ROW);
    page.names("it ");
    page.view.locale();
    page.update();
    assert_eq!(actions(&page, "r2"), ["it Move up", "it Move down"]);
    assert_eq!(*said(&page, "r2").help, format!("it {VERTICAL}"));
    act(&mut page, "r2", "it Move up");
    assert_eq!(order(&page), [2, 1, 3, 4, 5]);
}

#[test]
fn a_reader_started_later_is_told_too() {
    let mut page = list(ROW);
    page.view.set_theme(Theme::default());
    page.update();
    page.key(DOWN_KEY);
    page.view.set_theme(Theme { screen_reader: true, ..Theme::default() });
    page.update();
    assert_eq!(actions(&page, "r1"), ["Move down"]);
}

struct Model {
    rows: Vec<i64>,
    locked: i64,
    nothing: i64,
}

impl Model {
    fn target(&self, row: i64, down: bool) -> Option<usize> {
        let from = self.rows.iter().position(|&r| r == row).unwrap();
        let ahead: Vec<usize> = if down { (from + 1..self.rows.len()).collect() } else { (0..from).rev().collect() };
        let to = ahead.iter().position(|&i| self.rows[i] != self.nothing)?;
        let is_fixed = |&i: &usize| self.rows[i] == self.locked && self.locked != self.nothing;
        (row != self.locked && !ahead[..=to].iter().any(is_fixed)).then_some(ahead[to])
    }

    fn step(&mut self, row: i64, down: bool) {
        if let Some(to) = self.target(row, down) {
            let from = self.rows.iter().position(|&r| r == row).unwrap();
            self.rows.remove(from);
            self.rows.insert(to, row);
        }
    }
}

#[test]
fn random_moves_go_where_a_plain_list_goes() {
    let mut random = Random(setting("LOOM_FUZZED_SEED", 0x9E37_79B9_7F4A_7C15));
    let row = "if r != nothing { HStack { Text(\"\\(r)\") }.frame(height: 40).onTap {}.id(\"r\\(r)\").moveDisabled(r == locked) }";
    for _ in 0..setting("LOOM_FUZZED_ROUNDS", 60) {
        let (open, close, down, up) = [
            ("ScrollView { List {", "} }", DOWN_KEY, UP),
            ("VStack {", "}", DOWN_KEY, UP),
            ("HStack {", "}", RIGHT, LEFT),
            ("ScrollView(.horizontal) { List(.horizontal) {", "} }", RIGHT, LEFT),
        ][random.below(4)];
        let mut page = page(&format!(
            "state nothing = 0\n{open} for r in rows key r {{ {row} }}.onMove {{ rows.move(from: from, to: to) }} {close}"
        ));
        let mut model = Model { rows: vec![1, 2, 3, 4, 5], locked: 0, nothing: 0 };
        for _ in 0..30 {
            let row = 1 + random.below(6) as i64;
            match random.below(6) {
                0 => {
                    model.locked = row;
                    set(&mut page, "locked", &row.to_string());
                }
                1 => {
                    model.nothing = row;
                    set(&mut page, "nothing", &row.to_string());
                }
                2 => {
                    let len = 1 + random.below(6) as i64;
                    model.rows = (1..=len).collect();
                    let rows = Value::list(model.rows.iter().map(|&r| Value::Int(r)).collect());
                    let slot = page.view.slot("rows").unwrap();
                    page.view.set(slot, rows);
                    page.update();
                }
                _ if model.rows.contains(&row) && row != model.nothing => {
                    let name = format!("r{row}");
                    let ways = [model.target(row, false), model.target(row, true)];
                    let ways: Vec<usize> = (0..2).filter(|&i| ways[i].is_some()).collect();
                    let across = usize::from(down == RIGHT) * 2;
                    let names = ["Move up", "Move down", "Move earlier", "Move later"];
                    let wanted: Vec<&str> = ways.iter().map(|&i| names[across + i]).collect();
                    assert_eq!(actions(&page, &name), wanted, "{row} in {:?}", model.rows);
                    focus_on(&mut page, &name);
                    if random.below(3) == 0
                        && let Some(&way) = ways.get(random.below(2))
                    {
                        model.step(row, way == 1);
                        act(&mut page, &name, names[across + way]);
                    } else {
                        for _ in 0..1 + random.below(3) {
                            let goes_down = random.below(2) == 0;
                            model.step(row, goes_down);
                            let key = if goes_down { down } else { up };
                            assert_eq!(page.send(key, 0, true, random.below(2) == 0), Taken::Used);
                        }
                        page.update();
                    }
                    assert_eq!(page.focus(), name);
                }
                _ => {}
            }
            assert_eq!(order(&page), model.rows, "{open} locked {} nothing {}", model.locked, model.nothing);
        }
    }
}
