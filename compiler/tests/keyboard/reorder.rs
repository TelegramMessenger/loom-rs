use loom_page::drawing::{CHANGE_CONTENT, TAKES_FOCUS};
use loom_page::keys::Taken;
use loom_page::look::Theme;
use loom_page::pointer::{self, DOWN, MOVE, Pointer};
use loom_page::view::{Act, Event, FOCUSABLE, PRESS, Role, Spoken, To, WHOLE};
use loom_page::{Value, json};

use crate::page::Page;
use crate::spoken::{Random, setting};

const SIZE: (f64, f64) = (300.0, 400.0);
const UP: &str = "option+shift+up";
const DOWN_KEY: &str = "option+shift+down";
const LEFT: &str = "option+shift+left";
const RIGHT: &str = "option+shift+right";

const KEYS: &str = r#"
    .onKey("Alt+Shift+Up") { log.append("key up") }
    .onKey("Alt+Shift+Down") { log.append("key down") }
    .onKey("Alt+Shift+Left") { log.append("key left") }
    .onKey("Alt+Shift+Right") { log.append("key right") }
    .onKey("Alt+Down") { log.append("key down") }
    .onKey("Shift+Down") { log.append("key down") }
    .onKey("Ctrl+Alt+Shift+Down") { log.append("key down") }
    .onKey("Cmd+Alt+Shift+Down") { log.append("key down") }
    .onKey("Alt+Shift+Home") { log.append("key home") }
    .onKey("Enter") { log.append("key return") }
    .onKey("Space") { log.append("key space") }
    .onKey("Backspace") { log.append("key delete") }"#;
const QUIETLY: &str = r#".onMove { e =>
    rows.move(
        from: rows.findIndex(item => item == e.key),
        before: e.before == nil ? rows.count() : rows.findIndex(item => item == e.before)
    )
}"#;
const MOVES: &str = r#".onMove { e =>
    let from = rows.findIndex(item => item == e.key)
    let next = e.before == nil ? rows.count() : rows.findIndex(item => item == e.before)
    log.append("\(from)-\(next > from ? next - 1 : next)")
    rows.move(from: from, before: next)
}"#;

fn source(rows: &str) -> String {
    format!(
        r#"component Page {{
    state rows = [1, 2, 3, 4, 5]
    state locked = 0
    state off = false
    state log: [string] = []
    {rows}{KEYS}
}}"#
    )
}

fn page(rows: &str) -> Page {
    Page::open(&source(rows), SIZE)
}

fn with_star(rows: &str) -> Page {
    Page::open(&format!("extern image star\n\n{}", source(rows)), SIZE)
}

fn stack(rows: &str) -> String {
    format!("VStack(spacing: 8, alignment: .center) {{ {rows} }}")
}

fn list(row: &str) -> Page {
    page(&format!("ScrollView {{ List {{ for r in rows {{ {row} }}{MOVES} }}.disabled(off) }}"))
}

const ROW: &str = "Text(\"row \\(r)\").frame(width: 300, height: 40).onTap { }.id(\"r\\(r)\").movable(r != locked)";

fn focus_on(page: &mut Page, name: &str) {
    let id = page.id(name);
    assert_ne!(page.view.focus(To::Item(id, WHOLE)), 0);
    page.update();
}

pub fn set(page: &mut Page, name: &str, value: &str) {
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

pub fn actions(page: &Page, name: &str) -> Vec<String> {
    said(page, name).actions.iter().map(|a| a.to_string()).collect()
}

fn act(page: &mut Page, name: &str, action: &str) {
    let said = said(page, name);
    let index = said.actions.iter().position(|a| &**a == action).unwrap_or_else(|| panic!("no {action} in {said:?}"));
    page.view.act(said.id, said.part, Act::Other(index as u32));
    page.update();
}

fn in_a_stack(row: &str) -> Page {
    page(&format!("VStack {{ for r in rows {{ {row} }}{MOVES} }}"))
}

#[test]
fn a_row_is_a_stop_when_tab_passes_what_is_in_it() {
    let button = "Button(\"x\").onTap { }.focusable(off).id(\"x\\(r)\")";
    let mut page = in_a_stack(&format!("HStack {{ Text(\"\\(r)\") {button} }}.id(\"r\\(r)\")"));
    let rows = ["r1", "r2", "r3", "r4", "r5"];
    let buttons = ["x1", "x2", "x3", "x4", "x5"];
    assert_eq!(super::focus::around(&mut page), rows);
    focus_on(&mut page, "r2");
    page.key(DOWN_KEY);
    assert_eq!(order(&page), [1, 3, 2, 4, 5]);
    focus_on(&mut page, "x2");
    page.key(UP);
    assert_eq!((order(&page), page.focus()), (vec![1, 2, 3, 4, 5], "x2".into()), "from the button too");
    set(&mut page, "off", "true");
    assert_eq!(super::focus::around(&mut page), buttons);
    set(&mut page, "off", "false");
    assert_eq!(super::focus::around(&mut page), rows);
}

#[test]
fn a_row_of_several_views_is_a_stop_at_the_first_that_tab_may_take() {
    let mut page = in_a_stack("Text(\"a\").focusable(false).id(\"a\\(r)\") Text(\"b\").id(\"b\\(r)\")");
    assert_eq!(super::focus::around(&mut page), ["b1", "b2", "b3", "b4", "b5"]);
}

#[test]
fn a_row_that_is_not_focusable_itself_is_passed() {
    let row = "Button(\"\\(r)\").onTap { }.focusable(r != 2).frame(width: 300, height: 40).id(\"r\\(r)\")";
    let mut page = in_a_stack(row);
    assert_eq!(super::focus::around(&mut page), ["r1", "r3", "r4", "r5"]);
    focus_on(&mut page, "r2");
    page.key(DOWN_KEY);
    assert_eq!((order(&page), page.focus()), (vec![1, 3, 2, 4, 5], "r2".into()));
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
fn a_waiting_key_that_locks_a_row_leaves_it_no_way_to_move() {
    let mut page = list(
        "Text(\"row \\(r)\").frame(width: 300, height: 40).onTap { locked = r }.id(\"r\\(r)\").movable(r != locked)",
    );
    focus_on(&mut page, "r2");
    for key in [DOWN_KEY, "space"] {
        assert_eq!(page.send(key, 0, true, false), Taken::Used);
    }
    page.update();
    assert_eq!((order(&page), page.get("locked")), (vec![1, 3, 2, 4, 5], "2".into()));
    assert_eq!(actions(&page, "r2"), [""; 0]);
    assert_eq!((actions(&page, "r3"), actions(&page, "r4")), (vec!["Move up".into()], vec!["Move down".into()]));
}

#[test]
fn a_waiting_key_on_a_button_that_locks_its_row_leaves_the_row_no_way_to_move() {
    let row = "HStack(spacing: 8) { Text(\"row \\(r)\") Button(\"lock\").onTap { locked = r }.id(\"b\\(r)\") }.id(\"r\\(r)\").movable(r != locked)";
    let mut page = page(&stack(&format!("for r in rows {{ {row} }}{QUIETLY}")));
    focus_on(&mut page, "b2");
    for key in [DOWN_KEY, "space"] {
        assert_eq!(page.send(key, 0, true, false), Taken::Used);
    }
    page.update();
    assert_eq!((order(&page), page.get("locked")), (vec![1, 3, 2, 4, 5], "2".into()));
    let spoken = page.view.spoken().unwrap().entries();
    assert!(spoken.iter().all(|s| s.id != page.id("r2")));
    assert_eq!((actions(&page, "r3"), actions(&page, "r4")), (vec!["Move up".into()], vec!["Move down".into()]));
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
    let source = "ScrollView { List(spacing: 8) { for r in rows { Text(\"\\(r)\").onTap { }.id(\"r\\(r)\") } } }";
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
    assert_eq!(actions(&page, "r2").len(), 0);
    page.view.act(page.id("r2"), WHOLE, Act::Other(0));
    page.update();
    assert_eq!(order(&page), [1, 2, 3, 4, 5]);
}

fn across(container: &str, close: &str) -> Page {
    page(&format!(
        "{container} for r in rows {{ Text(\"\\(r)\").frame(width: 40, height: 40).onTap {{ }}.id(\"r\\(r)\") }}{QUIETLY} {close}"
    ))
}

#[test]
fn rows_across_move_with_left_and_right() {
    for (open, close) in [
        ("HStack(spacing: 8) {", "}"),
        ("ScrollView(.horizontal) { List(.horizontal, spacing: 8) {", "} }"),
        ("ScrollView(.horizontal) { HStack(spacing: 8) {", "} }"),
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
        assert_eq!(&*said(&page, "r1").help, "", "{open}");
        act(&mut page, "r1", "Move later");
        assert_eq!(order(&page), [2, 3, 1, 4, 5], "{open}");
    }
}

#[test]
fn left_and_right_follow_the_screen_from_right_to_left() {
    let mut page = across("ScrollView(.horizontal) { List(.horizontal, spacing: 8) {", "} }");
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
    let mut page = across("List(spacing: 8, columns: 3) {", "}");
    focus_on(&mut page, "r2");
    for key in [LEFT, RIGHT, UP, DOWN_KEY] {
        page.key(key);
    }
    assert_eq!(order(&page), [1, 2, 3, 4, 5]);
    assert_eq!(actions(&page, "r2"), [""; 0]);
}

#[test]
fn each_key_moves_the_nearest_row_that_goes_its_way() {
    let mut page = page(&format!(
        r#"state inner = [1, 2, 3]
    VStack(spacing: 8, alignment: .center) {{
        for r in rows {{
            HStack(spacing: 8) {{
                for i in inner {{ Text("\(r)\(i)").onTap {{ }}.id("c\(r)\(i)") }}{}
            }}
        }}{QUIETLY}
    }}"#,
        QUIETLY.replace("rows", "inner")
    ));
    focus_on(&mut page, "c22");
    page.key(RIGHT);
    assert_eq!((order(&page), page.get("inner")), (vec![1, 2, 3, 4, 5], "[1 3 2]".into()));
    page.key(DOWN_KEY);
    assert_eq!((order(&page), page.get("inner")), (vec![1, 3, 2, 4, 5], "[1 3 2]".into()));
    assert_eq!(page.focus(), "c22");
}

#[test]
fn a_row_that_draws_nothing_is_passed_with_the_one_beyond() {
    let mut page = list("if r != 3 { Text(\"\\(r)\").onTap { }.id(\"r\\(r)\") }");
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
    let moves = QUIETLY.replacen("e =>", "e =>\n    await sleep(1)", 1);
    let mut page = page(&stack(&format!("for r in rows {{ Text(\"\\(r)\").onTap {{ }}.id(\"r\\(r)\") }}{moves}")));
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
    let mut page = page(&stack(
        r#"for r in rows { Text("\(r)").onTap { }.id("r\(r)") }.onMove { e => log.append("\(rows.findIndex(item => item == e.key))") }"#,
    ));
    focus_on(&mut page, "r1");
    page.key(DOWN_KEY);
    page.key(DOWN_KEY);
    assert_eq!(
        (order(&page), page.get("log"), page.focus()),
        (vec![1, 2, 3, 4, 5], r#"["0" "0"]"#.into(), "r1".into())
    );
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
    let row = r#"HStack(spacing: 8) { Slider($level).id("s\(r)") Button("go").onTap { }.id("b\(r)") }"#;
    let mut page = page(&format!("state level = 0.5\n{}", stack(&format!("for r in rows {{ {row} }}{QUIETLY}"))));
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
    let row = r#"TextField($text).id("f\(r)")"#;
    let mut page = page(&format!("state text = \"\"\n{}", stack(&format!("for r in rows {{ {row} }}{QUIETLY}"))));
    let id = page.id("f2");
    page.view.focus(To::Item(id, WHOLE));
    page.update();
    page.keyboard = id;
    page.key(DOWN_KEY);
    assert_eq!(order(&page), [1, 2, 3, 4, 5]);
}

const CHATS: &str = r#"component Page(rows: [int] = []) {
    event moved(key: int, before: int)

    ScrollView {
        List {
            for r in rows key r {
                Text("row \(r)").frame(width: 300, height: 40).onTap { }.id("r\(r)")
            }
            .onMove { e => emit moved(e.key, e.before ?? -1) }
        }
    }.frame(height: 320).id("list")
}"#;

fn answer(page: &mut Page) {
    let mut moves = Vec::new();
    while let Some(event) = page.view.next_event() {
        match event {
            Event::Named { args, .. } => moves.push((args[0].as_int().unwrap(), args[1].as_int().unwrap())),
            Event::Scroll { id, to, .. } => _ = page.view.scrolled(id, to, to),
            event => panic!("{event:?}"),
        }
    }
    for (row, before) in moves {
        let from = page.rows().iter().position(|&r| r == row).unwrap();
        page.edit_rows(from, 1, &[]);
        let rows = page.rows();
        let to = rows.iter().position(|&r| r == before).unwrap_or(rows.len());
        page.edit_rows(to, 0, &[row]);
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
    assert_eq!((said(&page, "r1").role, &*said(&page, "r1").help), (Role::Row, ""));
    set(&mut page, "locked", "3");
    assert_eq!(actions(&page, "r2"), ["Move up"]);
    assert_eq!(actions(&page, "r4"), ["Move down"]);
    assert_eq!(actions(&page, "r3").len(), 0);
    act(&mut page, "r2", "Move up");
    assert_eq!(order(&page), [2, 1, 3, 4, 5]);
    assert_eq!((actions(&page, "r2"), actions(&page, "r1")), (vec!["Move down".into()], vec!["Move up".into()]));
    page.view.act(page.id("r2"), WHOLE, Act::Other(1));
    page.update();
    assert_eq!(order(&page), [2, 1, 3, 4, 5]);
}

#[test]
fn the_last_row_has_no_place_to_go_whatever_a_list_beside_it_shows() {
    let list = |rows: &str, name: &str| {
        format!(
            r#"ScrollView {{ List {{ for r in {rows} {{ Text("\(r)").frame(height: 20).id("{name}\(r)") }}.onMove {{ }} }} }}.id("{name}").frame(width: 50, height: 100)"#
        )
    };
    let mut page = page(&format!("HStack(spacing: 8) {{\n{}\n{}\n}}", list("rows", "a"), list("range(100)", "b")));
    let id = page.id("b");
    for step in 0..40 {
        let at = 20.0 * f64::from(step);
        page.view.scrolled(id, at, at);
        page.update();
        for count in 2..6 {
            let rows: Vec<i64> = (1..=count).collect();
            set(&mut page, "rows", &format!("{rows:?}"));
            assert_eq!(actions(&page, &format!("a{count}")), ["Move up"], "{count} rows beside row {step}");
        }
    }
}

#[test]
fn a_lone_row_has_no_place_to_go() {
    let mut page = list(ROW);
    set(&mut page, "rows", "[1, 2]");
    assert_eq!((actions(&page, "r1"), actions(&page, "r2")), (vec!["Move down".into()], vec!["Move up".into()]));
    set(&mut page, "rows", "[1]");
    assert_eq!(actions(&page, "r1").len(), 0);
}

#[test]
fn moves_come_after_a_row_s_own_actions_and_its_swipes() {
    let mut page = list(
        r#"Text("\(r)")
            .onTap { }
            .id("r\(r)")
            .onAccessibilityAction(["Pin"]) { log.append("pin") }
            .accessibility(hint: "Opens it")
            .reveal(trailing: [RevealAction(id: "delete", title: "Delete")])
            .onReveal { action => log.append(action) }"#,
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
    let row = r#"HStack(spacing: 8) { Text("name") Text("\(r)") }.id("r\(r)")"#;
    let rows = |tail: &str| page(&stack(&format!("for r in rows {{ {row} }}{tail}")));
    let plain = rows("");
    assert!(plain.view.spoken().unwrap().entries().iter().all(|s| s.id != plain.id("r2")));
    let mut moves = rows(QUIETLY);
    let whole = said(&moves, "r2");
    assert_eq!((whole.role, &*whole.label, &*whole.value_text, &*whole.help), (Role::Group, "name", "2", ""));
    act(&mut moves, "r2", "Move down");
    assert_eq!(order(&moves), [1, 3, 2, 4, 5]);
}

#[test]
fn the_part_of_a_row_that_takes_the_focus_has_its_moves() {
    let page = list("Divider()\nText(\"head \\(r)\").id(\"h\\(r)\")\nText(\"row\").onTap { }.id(\"r\\(r)\")");
    assert_eq!((actions(&page, "h2").len(), actions(&page, "r2").len()), (0, 2));
    let page = list(
        "Rectangle().frame(height: 4).id(\"b\\(r)\")\nText(\"head \\(r)\").id(\"h\\(r)\")\nText(\"row\").id(\"r\\(r)\")",
    );
    assert_eq!((actions(&page, "h2").len(), actions(&page, "r2").len()), (2, 0));
    let star = r#"Rectangle().frame(height: 4) Image(.star).accessibility("Star").id("r\(r)")"#;
    let page = with_star(&format!("ScrollView {{ List {{ for r in rows {{ {star} }}{MOVES} }} }}"));
    assert_eq!((actions(&page, "r2").len(), &*said(&page, "r2").label), (2, "Star"));
}

const TEXT: &str = "Text(\"row \\(r)\").frame(width: 300, height: 40).id(\"r\\(r)\").movable(r != locked)";

fn beside_buttons(rows: &str) -> String {
    stack(&format!(r#"Button("before").onTap {{ }}.id("before") {rows} Button("after").onTap {{ }}.id("after")"#))
}

fn between(rows: &str) -> Page {
    page(&beside_buttons(rows))
}

fn listed_beside_buttons(row: &str, tail: &str) -> String {
    beside_buttons(&format!("ScrollView {{ List {{ for r in rows {{ {row} }}{tail} }} }}.frame(height: 220)"))
}

fn listed(row: &str, tail: &str) -> Page {
    page(&listed_beside_buttons(row, tail))
}

fn by_tab(page: &mut Page) -> Vec<String> {
    let mut names = Vec::new();
    page.view.focus(To::First);
    page.update();
    loop {
        names.push(page.focus());
        if page.key("tab") == Taken::LeavesForward {
            break;
        }
    }
    let mut back = Vec::new();
    page.view.focus(To::Last);
    page.update();
    loop {
        back.push(page.focus());
        if page.key("shift+tab") == Taken::LeavesBack {
            break;
        }
    }
    back.reverse();
    assert_eq!(names, back);
    names
}

#[test]
fn a_list_of_texts_is_one_stop_where_its_rows_move() {
    assert_eq!(by_tab(&mut listed(TEXT, "")), ["before", "after"]);
    let mut page = listed(TEXT, MOVES);
    assert_eq!(by_tab(&mut page), ["before", "r1", "after"]);
    focus_on(&mut page, "r1");
    for (key, focus) in [("down", "r2"), ("down", "r3"), ("end", "r5"), ("home", "r1"), ("down", "r2")] {
        assert_eq!(page.key(key), Taken::Used, "{key}");
        assert_eq!(page.focus(), focus, "{key}");
    }
    assert_eq!(page.key(DOWN_KEY), Taken::Used);
    assert_eq!((order(&page), page.focus()), (vec![1, 3, 2, 4, 5], "r2".into()));
    page.key("tab");
    page.key("shift+tab");
    assert_eq!((page.focus(), page.get("log")), ("r2".into(), r#"["1-2"]"#.into()));
}

#[test]
fn each_text_of_a_stack_is_a_stop_where_it_moves() {
    let stack = |open: &str, tail: &str| between(&format!("{open} {{ for r in rows {{ {TEXT} }}{tail} }}"));
    for open in ["VStack(spacing: 8, alignment: .center)", "HStack(spacing: 8)"] {
        assert_eq!(by_tab(&mut stack(open, "")), ["before", "after"], "{open}");
        assert_eq!(by_tab(&mut stack(open, MOVES)), ["before", "r1", "r2", "r3", "r4", "r5", "after"], "{open}");
    }
    let grid =
        |tail: &str| format!("ScrollView {{ List(spacing: 8, columns: 2) {{ for r in rows {{ {TEXT} }}{tail} }} }}");
    assert_eq!(by_tab(&mut between(&grid(MOVES))), ["before", "after"], "no row of a grid can move yet");
}

#[test]
fn a_row_that_can_t_move_takes_no_focus_of_its_own() {
    let mut page = listed(TEXT, MOVES);
    focus_on(&mut page, "r2");
    set(&mut page, "locked", "2");
    assert_eq!(page.focus(), "r3");
    page.key("up");
    assert_eq!(page.focus(), "r1");
    set(&mut page, "locked", "0");
    page.key("down");
    assert_eq!(page.focus(), "r2");
    let mut page = listed("Text(\"row\").sticky().id(\"r\\(r)\")", MOVES);
    assert_eq!(by_tab(&mut page), ["before", "after"]);
}

#[test]
fn a_row_leaves_the_focus_to_what_takes_it_inside() {
    let row = "VStack(spacing: 8, alignment: .center) { Text(\"\\(r)\") Button(\"b\").onTap { }.disabled(r == locked).id(\"b\\(r)\") }.id(\"r\\(r)\")";
    let mut page = listed(row, MOVES);
    assert_eq!(by_tab(&mut page), ["before", "b1", "after"]);
    focus_on(&mut page, "b1");
    page.key("down");
    assert_eq!(page.focus(), "b2");
    set(&mut page, "locked", "3");
    page.key("down");
    assert_eq!(page.focus(), "r3", "its button is disabled");
    page.key(UP);
    assert_eq!((order(&page), page.focus()), (vec![1, 3, 2, 4, 5], "r3".into()));
    assert_eq!((said(&page, "r3").flags & FOCUSABLE, said(&page, "r2").flags & FOCUSABLE), (FOCUSABLE, 0));
    set(&mut page, "locked", "0");
    assert_eq!(page.focus(), "b3", "and here it isn't any more");
    assert_eq!(said(&page, "r3").flags & FOCUSABLE, 0);
    let link = r#"Text { Span("a") Span("site").link("https://a.b") }.id("r\(r)")"#;
    let mut page = listed(link, MOVES);
    assert_eq!(by_tab(&mut page), ["before", "r1:1", "after"]);
}

fn fading(states: &str, rows: &str) -> Page {
    let source = format!(
        r#"component Page {{
    {states}
    state log: [string] = []

    VStack(spacing: 8, alignment: .center) {{
        {rows}{MOVES}
    }}.contentAnimation(.easeOut(0.5))
}}"#
    );
    Page::open(&source, SIZE)
}

#[test]
fn a_view_that_fades_out_of_a_row_takes_no_focus() {
    let mut page = fading(
        "state rows = [1, 2]\n    state shown = true",
        r#"for r in rows {
            VStack(spacing: 8, alignment: .center) {
                Text("\(r)")
                if shown { Button("b").onTap { }.id("b\(r)").transition(.fade) }
            }.id("r\(r)")
        }"#,
    );
    focus_on(&mut page, "b2");
    set(&mut page, "shown", "false");
    let drawing = page.view.drawing().unwrap();
    assert!(drawing.entries().iter().any(|e| drawing.leaving(e) && *drawing.look(e).name == *"b2"));
    assert_eq!(page.focus(), "r2");
    assert_eq!(actions(&page, "r2"), ["Move up"]);
    assert_eq!(by_tab(&mut page), ["r1", "r2"]);
}

#[test]
fn a_view_that_fades_back_into_a_row_takes_the_focus_again() {
    let button = "Button(\"b\").onTap { }.id(\"b\\(r)\").transition(.fade)";
    for button in [format!("if shown {{ {button} }}"), format!("{button}.hidden(!shown)")] {
        let mut page = fading(
            "state rows = [1, 2]\n    state shown = true",
            &format!(
                r#"for r in rows {{ VStack(spacing: 8, alignment: .center) {{ Text("\(r)") {button} }}.id("r\(r)") }}"#
            ),
        );
        for _ in 0..2 {
            set(&mut page, "shown", "false");
            page.now += 0.1;
            assert_eq!(by_tab(&mut page), ["r1", "r2"], "{button}");
            set(&mut page, "shown", "true");
            page.now += 0.1;
            assert_eq!(by_tab(&mut page), ["b1", "b2"], "{button}");
        }
    }
}

#[test]
fn a_hidden_view_that_fades_leaves_the_focus_to_the_rest_of_its_row() {
    let hidden = ".transition(.fade).hidden(r == gone)";
    let text = |id: &str, tail: &str| format!("Text(\"{id}\").id(\"{id}\\(r)\"){tail}");
    let button = format!("Button(\"b\").onTap {{ }}.id(\"b\\(r)\"){hidden}");
    let shape = "Rectangle().frame(width: 20, height: 20).id(\"s\\(r)\")";
    for (row, stops) in [
        (format!("{}\n{}", text("t", hidden), text("u", "")), ["t1", "u2", "t3"]),
        (format!("{}\n{}", text("t", ""), text("u", hidden)), ["t1", "t2", "t3"]),
        (format!("{button}\n{}", text("t", "")), ["b1", "t2", "b3"]),
        (format!("{}\n{button}", text("t", "")), ["b1", "t2", "b3"]),
        (format!("{shape}\n{}", text("t", hidden)), ["t1", "s2", "t3"]),
    ] {
        let mut page = fading("state rows = [1, 2, 3]\n    state gone = 0", &format!("for r in rows {{ {row} }}"));
        set(&mut page, "gone", "2");
        page.now += 0.1;
        page.update();
        let drawing = page.view.drawing().unwrap();
        assert!(drawing.entries().iter().any(|e| drawing.leaving(e)), "{row}");
        assert_eq!(by_tab(&mut page), stops, "{row}");
        page.now += 1.0;
        page.update();
        assert_eq!(by_tab(&mut page), stops, "{row}");
    }
}

#[test]
fn a_row_keeps_the_focus_when_its_first_text_fades() {
    let mut page = fading(
        "state rows = [1, 2, 3]\n    state gone = 0",
        r#"for r in rows {
            Text("t").id("t\(r)").transition(.fade).hidden(r == gone)
            Text("u").id("u\(r)")
        }"#,
    );
    focus_on(&mut page, "t2");
    set(&mut page, "gone", "2");
    assert_eq!(page.focus(), "u2");
    page.key(DOWN_KEY);
    assert_eq!((order(&page), page.focus()), (vec![1, 3, 2], "u2".into()));
}

#[test]
fn a_part_that_draws_nothing_can_keep_its_row_from_the_focus() {
    let text = TEXT.replace(".movable(r != locked)", "");
    for part in ["Spacer().movable(false)", "Text(\"no\").hidden().movable(false)"] {
        let mut page = between(&stack(&format!("for r in rows {{ if r == locked {{ {part} }} {text} }}{MOVES}")));
        set(&mut page, "rows", "[1, 2, 3]");
        for (locked, stops) in [("2", &["r1", "r3"][..]), ("0", &["r1", "r2", "r3"]), ("1", &["r2", "r3"])] {
            set(&mut page, "locked", locked);
            let found = by_tab(&mut page);
            assert_eq!(found[1..found.len() - 1], *stops, "{part} {locked}");
        }
    }
}

#[test]
fn a_button_shown_again_as_its_fade_ends_takes_the_focus_from_every_row_around_it() {
    let mut page = fading(
        "state rows = [1, 2]\n    state gone = 0",
        r#"for r in rows {
            VStack(spacing: 8, alignment: .center) {
                for k in [1] { Button("b").onTap { }.id("b\(r)").transition(.fade).hidden(r == gone) }
                .onMove { }
            }.id("r\(r)")
        }"#,
    );
    assert_eq!(by_tab(&mut page), ["b1", "b2"]);
    set(&mut page, "gone", "2");
    assert_eq!(by_tab(&mut page), ["b1", "r2"]);
    page.now += 1.0;
    set(&mut page, "gone", "0");
    assert_eq!(by_tab(&mut page), ["b1", "b2"]);
}

#[test]
fn a_row_takes_the_focus_when_the_button_beside_its_text_is_gone() {
    for fades in ["", ".transition(.fade)"] {
        let button = format!("if r != locked {{ Button(\"b\").onTap {{ }}.id(\"b\\(r)\"){fades} }}");
        for row in [format!("{TEXT}\n{button}"), format!("{button}\n{TEXT}")] {
            let row = row.replace(".movable(r != locked)", "");
            let mut page = between(&stack(&format!("for r in rows {{ {row} }}{MOVES}")));
            set(&mut page, "rows", "[1, 2, 3]");
            for gone in ["1", "2", "3"] {
                assert_eq!(by_tab(&mut page), ["before", "b1", "b2", "b3", "after"], "{row}");
                set(&mut page, "locked", gone);
                let stops = ["1", "2", "3"].map(|r| format!("{}{r}", if r == gone { "r" } else { "b" }));
                assert_eq!(by_tab(&mut page)[1..4], stops, "{row}");
                set(&mut page, "locked", "0");
            }
        }
    }
}

#[test]
fn the_first_text_of_a_row_takes_the_focus_after_a_sort() {
    let mut page = between(&stack(&format!(
        r#"for r in rows {{ for k in r == locked ? [2, 1] : [1, 2] {{ Text("part").id("r\(r)k\(k)") }} }}{MOVES}"#
    )));
    set(&mut page, "rows", "[1, 2, 3]");
    for turned in [1, 2, 3] {
        set(&mut page, "locked", &turned.to_string());
        let first = |r: i32| format!("r{r}k{}", if r == turned { 2 } else { 1 });
        assert_eq!(by_tab(&mut page), ["before".into(), first(1), first(2), first(3), "after".into()]);
    }
}

#[test]
fn a_row_takes_the_focus_when_the_rows_in_it_are_gone() {
    let mut page = between(&stack(&format!(
        r#"for r in rows {{
            VStack(spacing: 8, alignment: .center) {{
                Text("\(r)")
                for i in range(r == locked ? 0 : 2) {{ Text("i").id("r\(r)i\(i)") }}
                .onMove {{ }}
            }}.id("r\(r)")
        }}{MOVES}"#
    )));
    set(&mut page, "rows", "[1, 2]");
    assert_eq!(by_tab(&mut page), ["before", "r1i0", "r1i1", "r2i0", "r2i1", "after"]);
    set(&mut page, "locked", "2");
    assert_eq!(by_tab(&mut page), ["before", "r1i0", "r1i1", "r2", "after"]);
    set(&mut page, "locked", "1");
    assert_eq!(by_tab(&mut page), ["before", "r1", "r2i0", "r2i1", "after"]);
}

#[test]
fn only_rows_that_come_are_looked_at_for_the_focus() {
    let row = "Text(\"\\(r)\").frame(height: 40).movable(l10n(\"\\(r)\") != \"7\")";
    let mut page = Page::open_quiet(
        &format!(
            "component Page(rows: [int] = []) {{ ScrollView {{ List(spacing: 8) {{ for r in rows key r {{ {row} }}.onMove {{ }} }} }} }}"
        ),
        SIZE,
    );
    page.give_rows("rows", (0..1000).collect());
    let id = page.view.drawing().unwrap().entries()[0].id;
    page.view.scrolled(id, 4000.0, 4000.0);
    page.update();
    page.strings_asked();
    let rows = page.view.work().rows;
    page.view.scrolled(id, 4400.0, 4400.0);
    page.update();
    let came = page.view.work().rows - rows;
    let asked = page.strings_asked();
    assert!((1..20).contains(&came), "{came}");
    assert_eq!(asked, came);
}

#[test]
fn a_text_that_gets_a_link_leaves_the_focus_to_it() {
    let row = "Text { Span(\"site\").link(r == locked ? \"https://a.b\" : \"\") }.id(\"r\\(r)\")";
    let mut page = between(&stack(&format!("for r in rows {{ {row} }}{MOVES}")));
    assert_eq!(by_tab(&mut page), ["before", "r1", "r2", "r3", "r4", "r5", "after"]);
    set(&mut page, "locked", "2");
    assert_eq!(by_tab(&mut page), ["before", "r1", "r2:0", "r3", "r4", "r5", "after"]);
    set(&mut page, "locked", "3");
    assert_eq!(by_tab(&mut page), ["before", "r1", "r2", "r3:0", "r4", "r5", "after"]);
}

#[test]
fn a_quiet_row_takes_the_focus_once_it_is_said() {
    let row = "Text(\"row\").accessibility(hidden: r == locked).id(\"r\\(r)\")";
    let mut page = page(&stack(&format!("if !off {{ {} }}", stack(&format!("for r in rows {{ {row} }}{MOVES}")))));
    set(&mut page, "off", "true");
    set(&mut page, "locked", "2");
    set(&mut page, "off", "false");
    assert_eq!(by_tab(&mut page), ["r1", "r3", "r4", "r5"]);
    set(&mut page, "locked", "1");
    assert_eq!(by_tab(&mut page), ["r2", "r3", "r4", "r5"]);
}

#[test]
fn the_view_that_says_something_takes_the_focus_of_its_row() {
    for (row, focus) in [
        ("Rectangle().frame(height: 4).id(\"b\\(r)\")\nText(\"row\").id(\"r\\(r)\")\nText(\"more\")", "r1"),
        ("Rectangle().frame(height: 4).id(\"b\\(r)\")\nRectangle().frame(height: 4).id(\"r\\(r)\")", "b1"),
        ("Text(\"quiet\").accessibility(hidden: true)\nRectangle().frame(height: 4).id(\"r\\(r)\")", "r1"),
    ] {
        assert_eq!(by_tab(&mut listed(row, MOVES)), ["before", focus, "after"], "{row}");
    }
    let mut page = listed("Text(\"quiet\").accessibility(hidden: true).id(\"r\\(r)\")", MOVES);
    assert_eq!(by_tab(&mut page), ["before", "after"]);
}

#[test]
fn a_row_with_rows_that_move_leaves_the_focus_to_them() {
    let rows = |inner: &str, tail: &str| {
        between(&stack(&format!(
            r#"for r in rows {{
                VStack(spacing: 8, alignment: .center) {{
                    Text("group")
                    for k in {inner} {{ Text("part").id("p\(r)-\(k)").movable(r != locked) }}{tail}
                }}.id("g\(r)")
            }}{MOVES}"#
        )))
    };
    let mut page = rows("r == 2 ? [] : [1, 2]", ".onMove { log.append(\"part\") }");
    set(&mut page, "rows", "[1, 2, 3]");
    assert_eq!(by_tab(&mut page), ["before", "p1-1", "p1-2", "g2", "p3-1", "p3-2", "after"]);
    set(&mut page, "locked", "3");
    assert_eq!(by_tab(&mut page), ["before", "p1-1", "p1-2", "g2", "g3", "after"]);
    let mut page = rows("[1, 2]", "");
    set(&mut page, "rows", "[1, 2]");
    assert_eq!(by_tab(&mut page), ["before", "g1", "g2", "after"]);
}

#[test]
fn a_focused_text_that_moves_leaves_other_keys_to_the_page() {
    let mut page = listed(TEXT, MOVES);
    focus_on(&mut page, "r2");
    for key in ["space", "return", "delete"] {
        set(&mut page, "log", "[]");
        assert_eq!((page.key(key), page.get("log")), (Taken::Used, format!("[\"key {key}\"]")), "{key}");
    }
    assert_eq!(page.key("menu"), Taken::Unused);
    let mut page = Page::open(&source(&listed_beside_buttons(TEXT, MOVES)).replace(KEYS, ""), SIZE);
    focus_on(&mut page, "r2");
    for key in ["space", "return", "delete", "menu"] {
        assert_eq!((page.key(key), page.get("log")), (Taken::Unused, "[]".into()), "{key} on a page without handlers");
    }
    let mut page = listed(&format!("{TEXT}.onMenu {{ log.append(\"menu \\(r)\") }}"), MOVES);
    focus_on(&mut page, "r2");
    assert_eq!((page.key("menu"), page.get("log")), (Taken::Used, r#"["menu 2"]"#.into()));
}

fn around_moving_texts(inner: &str, outer: &str) -> Page {
    between(&format!(
        "{}{outer}",
        stack(&format!("{}{inner}", stack(&format!("List {{ for r in rows {{ {TEXT} }}{MOVES} }}.disabled(off)"))))
    ))
}

fn click_on(page: &mut Page, name: &str) {
    let (id, now) = (page.id(name), page.now);
    let c = page.view.corners(id, now).unwrap();
    let (x, y) = ((c[0].0 + c[2].0) / 2.0, (c[0].1 + c[2].1) / 2.0);
    let press = Pointer { action: DOWN, clicks: 1, x, y, time: now, ..Pointer::default() };
    let result = page.view.pointer(&press);
    page.view.pointer(&Pointer { action: pointer::UP, ..press });
    page.work_control(result.item);
    page.give_keyboard(result.flags);
    page.update();
}

#[test]
fn return_on_a_text_that_moves_does_what_a_click_on_it_does() {
    let (tap, outer) = (".onTap { log.append(\"inner\") }", ".onTap { log.append(\"outer\") }");
    let hold = ".onLongPress { log.append(\"held\") }";
    let both = format!("{hold}{tap}");
    for (inner, outer, runs) in [
        ("", outer, "outer"),
        (tap, outer, "inner"),
        (&both, outer, "inner"),
        (hold, outer, ""),
        (&format!("{tap}.disabled(true)"), "", ""),
        ("", "", ""),
    ] {
        let mut page = around_moving_texts(inner, outer);
        let is_disabled = inner.contains("disabled");
        click_on(&mut page, "r2");
        let once = if runs.is_empty() { "[]".to_string() } else { format!("[\"{runs}\"]") };
        assert_eq!(page.get("log"), once, "a click, {inner} {outer}");
        assert_eq!(page.focus(), if is_disabled { "" } else { "r2" });
        if is_disabled {
            continue;
        }
        for key in ["return", "space"] {
            set(&mut page, "log", "[]");
            let taken = page.key(key);
            let expected = if runs.is_empty() { format!("[\"key {key}\"]") } else { once.clone() };
            assert_eq!((taken, page.get("log")), (Taken::Used, expected), "{key}, {inner} {outer}");
        }
        set(&mut page, "log", "[]");
        let said = said(&page, "r2");
        assert_eq!(said.flags & PRESS != 0, !runs.is_empty(), "{inner} {outer}");
        page.view.act(said.id, said.part, Act::Press);
        page.update();
        assert_eq!(page.get("log"), once, "a screen reader's press, {inner} {outer}");
        page.key(DOWN_KEY);
        assert_eq!((page.focus(), order(&page)), ("r2".into(), vec![1, 3, 2, 4, 5]));
    }
}

#[test]
fn return_on_a_disabled_text_that_moves_does_what_a_click_on_it_does() {
    let mut page = around_moving_texts("", ".onTap { log.append(\"outer\") }");
    focus_on(&mut page, "r2");
    set(&mut page, "off", "true");
    assert_eq!((page.focus(), said(&page, "r2").flags & PRESS), ("r2".into(), 0));
    for key in ["return", "space"] {
        set(&mut page, "log", "[]");
        assert_eq!((page.key(key), page.get("log")), (Taken::Used, r#"["outer"]"#.into()), "{key}");
    }
    set(&mut page, "log", "[]");
    click_on(&mut page, "r2");
    assert_eq!(page.get("log"), r#"["outer"]"#);
}

fn moving_controls(control: &str) -> String {
    let rows = stack(&stack(&format!("for r in rows {{ {control}.id(\"r\\(r)\") }}{MOVES}")));
    beside_buttons(&format!("{rows}.onTap {{ log.append(\"outer\") }}"))
}

#[test]
fn return_on_a_control_that_moves_does_what_a_click_on_it_does() {
    let (own, outer) = ("[\"own\"]", "[\"outer\"]");
    let own_tap = |control: &str| format!("{control}.onTap {{ log.append(\"own\") }}");
    let options = r#"{ Option(0) { Text("a") } Option(1) { Text("b") } }"#;
    for (row, leaves_the_keys_to_the_page, once) in [
        (format!("ComboBox(0) {options}").as_str(), false, "[]"),
        (&format!("Segments(0) {options}"), true, "[]"),
        ("Progress(0.5)", false, outer),
        ("Spinner()", false, outer),
        (&own_tap("Toggle(off)"), false, own),
        (&own_tap("CheckBox(off)"), false, own),
        (&own_tap("RadioButton(off, true)"), false, own),
    ] {
        let mut page = page(&moving_controls(row));
        click_on(&mut page, "r2");
        assert_eq!((page.get("log"), page.focus()), (once.into(), "r2".into()), "a click on {row}");
        let said = said(&page, "r2");
        assert_eq!(said.flags & PRESS != 0, once != "[]", "{row}");
        set(&mut page, "log", "[]");
        page.view.act(said.id, said.part, Act::Press);
        page.update();
        assert_eq!(page.get("log"), once, "a screen reader's press on {row}");
        for key in ["return", "space"] {
            set(&mut page, "log", "[]");
            let log = if leaves_the_keys_to_the_page { format!("[\"key {key}\"]") } else { once.into() };
            assert_eq!((page.key(key), page.get("log")), (Taken::Used, log), "{key} on {row}");
        }
    }
}

#[test]
fn return_on_a_switch_that_moves_flips_it_as_a_click_does() {
    for (control, option, change) in [
        ("Toggle", "", "now => off = now"),
        ("CheckBox", "", "now => off = now"),
        ("RadioButton", ", true", "off = true"),
    ] {
        for (row, log) in [
            (format!("{control}($off{option})"), "[]"),
            (format!("{control}(off{option}).onChange {{ {change}; log.append(\"change\") }}"), "[\"change\"]"),
            (format!("{control}(off{option})"), "[\"outer\"]"),
        ] {
            let mut page = Page::open_quiet(&source(&moving_controls(&row)), SIZE);
            let flips = log != "[\"outer\"]";
            click_on(&mut page, "r2");
            let clicked = (page.get("log"), page.get("off"), page.focus());
            assert_eq!(clicked, (log.into(), flips.to_string(), "r2".into()), "a click on {row}");
            for key in ["return", "space"] {
                set(&mut page, "log", "[]");
                set(&mut page, "off", "false");
                let pressed = (page.key(key), page.get("log"), page.get("off"));
                assert_eq!(pressed, (Taken::Used, log.into(), flips.to_string()), "{key} on {row}");
            }
        }
    }
}

#[test]
fn a_disabled_text_keeps_the_focus_and_is_no_stop() {
    let mut page = between(&format!("{}.disabled(off)", stack(&format!("for r in rows {{ {TEXT} }}{MOVES}"))));
    focus_on(&mut page, "r2");
    set(&mut page, "off", "true");
    assert_eq!(page.focus(), "r2");
    assert_eq!((page.key(DOWN_KEY), page.get("log")), (Taken::Used, r#"["key down"]"#.into()));
    page.key("tab");
    assert_eq!((page.focus(), order(&page)), ("after".into(), vec![1, 2, 3, 4, 5]));
    assert_eq!(by_tab(&mut page), ["before", "after"]);
}

#[test]
fn the_app_and_a_reader_hear_that_a_text_takes_the_focus() {
    let mut page = listed(TEXT, MOVES);
    let takes = |page: &Page, name: &str| {
        let (id, drawing) = (page.id(name), page.view.drawing().unwrap());
        let at = drawing.entries().iter().position(|e| e.id == id).unwrap();
        let what = drawing.changes().iter().find(|c| c.0 == at as u32).map_or(0, |c| c.1);
        (drawing.look(&drawing.entries()[at]).flags & TAKES_FOCUS != 0, what & CHANGE_CONTENT != 0)
    };
    let hears = |page: &Page, name: &str| (said(page, name).flags & FOCUSABLE != 0, actions(page, name).len());
    assert_eq!((takes(&page, "r2").0, hears(&page, "r2")), (true, (true, 2)));
    set(&mut page, "locked", "2");
    assert_eq!((takes(&page, "r2"), hears(&page, "r2")), ((false, true), (false, 0)));
    assert_eq!(takes(&page, "r4"), (true, false));
    set(&mut page, "locked", "0");
    assert_eq!((takes(&page, "r2"), hears(&page, "r2")), ((true, true), (true, 2)));
    set(&mut page, "log", "[1]");
    assert_eq!(takes(&page, "r2"), (true, false));
    focus_on(&mut page, "r4");
    assert_eq!(page.focus(), "r4");
    let (_, y) = page.view.corners(page.id("r3"), f64::INFINITY).unwrap()[0];
    page.view.pointer(&Pointer { action: MOVE, x: 20.0, y: y + 10.0, time: page.now, ..Pointer::default() });
    page.update();
    assert_eq!(takes(&page, "r3"), (true, false), "the pointer is over it");
}

#[test]
fn a_reader_hears_that_another_view_of_the_row_takes_the_focus() {
    let row = r#"Rectangle().id("a\(r)") Rectangle().accessibility(r == locked ? "second" : "").id("b\(r)")"#;
    for off in ["false", "true"] {
        let mut page = page(&format!("{}.disabled(off)", stack(&format!("for r in rows {{ {row} }}{MOVES}"))));
        set(&mut page, "off", off);
        let is_said = |page: &Page, name: &str| {
            let id = page.id(name);
            page.view.spoken().unwrap().entries().iter().any(|s| s.id == id)
        };
        assert_eq!((is_said(&page, "a2"), is_said(&page, "b2")), (true, false), "off: {off}");
        set(&mut page, "locked", "2");
        assert_eq!((is_said(&page, "a2"), is_said(&page, "b2")), (false, true), "off: {off}");
    }
}

#[test]
fn a_reader_finds_a_lone_row_and_one_without_words() {
    let empty = "Text(\"\").frame(width: 300, height: 40).id(\"r\\(r)\")";
    let mute = r#"VStack(spacing: 8, alignment: .center) { Image(.star).accessibility(hidden: true) }.id("r\(r)")"#;
    for (row, role) in [(TEXT, Role::Text), (empty, Role::Text), (mute, Role::Group)] {
        for rows in ["[1]", "[1, 2]"] {
            let mut page = with_star(&beside_buttons(&stack(&format!("for r in rows {{ {row} }}{MOVES}"))));
            set(&mut page, "rows", rows);
            focus_on(&mut page, "r1");
            let said = said(&page, "r1");
            assert_eq!((said.flags & FOCUSABLE, said.role), (FOCUSABLE, role), "{row} {rows}");
            assert_eq!(said.actions.len(), usize::from(rows != "[1]"), "{row} {rows}");
        }
    }
}

#[test]
fn a_long_list_of_texts_is_walked_and_moved_by_the_keys() {
    let mut page = Page::open(&CHATS.replacen(".onTap { }", "", 1), SIZE);
    page.give_rows("rows", (0..1000).collect());
    page.view.focus(To::First);
    page.update();
    let first = page.focus();
    page.key("end");
    page.update();
    assert_eq!(page.focus(), "r999");
    page.key("home");
    page.update();
    assert_eq!(page.focus(), first);
    page.key("down");
    assert!(page.press_with(DOWN_KEY, 0, true, false));
    answer(&mut page);
    page.update();
    assert_eq!((&page.rows()[..4], page.focus().as_str()), (&[0, 2, 1, 3][..], "r1"));
}

#[test]
fn the_app_gives_the_names_in_its_language() {
    let mut page = list(ROW);
    page.names("it ");
    page.view.locale();
    page.update();
    assert_eq!(actions(&page, "r2"), ["it Move up", "it Move down"]);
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

fn old_page_with_rules(random: &mut Random) -> String {
    let (open, close) = [
        ("ScrollView { List(spacing: 0) {", "} }"),
        ("VStack(spacing: 0) {", "}"),
        ("ScrollView(.horizontal) { List(.horizontal, spacing: 0) {", "} }"),
    ][random.below(3)];
    let mut rule = |name: &str| {
        let conditions = [
            "r == a",
            "r % 5 == b",
            "i % 7 == b + 2",
            "b == 1",
            "lifted",
            "count(rows) < 9",
            "l10n(\"\\(r)\") == \"7\"",
        ];
        let rules = ["moveDisabled", "section", "sticky"];
        let (rule, condition) = (rules[random.below(3)], conditions[random.below(conditions.len())]);
        format!("Text(\"{name} \\(r)\").frame(width: 60, height: 40).{rule}({condition})")
    };
    let (one, other) = (rule("one"), rule("other"));
    let row = rows_of(random.below(7), one, other);
    format!(
        "state rows = []\nstate a = 0\nstate b = 0\n{open}\nfor r, i in rows key r % 50 {{\n{row}\n}}.onMove {{ rows.move(from: from, to: to) }}\n{close}"
    )
}

fn page_with_rules(random: &mut Random) -> String {
    let (open, close) = [
        ("ScrollView { List {", "} }"),
        ("VStack(alignment: .center) {", "}.justify(.center)"),
        ("ScrollView(.horizontal) { List(.horizontal) {", "} }"),
    ][random.below(3)];
    let mut rule = |name: &str| {
        let conditions = [
            "r == a",
            "r % 5 == b",
            "i % 7 == b + 2",
            "b == 1",
            "rows.count() < 9",
            "rows.findIndex(row => row == r) == b",
        ];
        let (sticks, condition) = (random.below(3) == 0, conditions[random.below(conditions.len())]);
        let text = format!("Text(\"{name} \\(r)\").frame(width: 60, height: 40)");
        match sticks {
            true => format!("if {condition} {{ {text}.sticky() }} else {{ {text} }}"),
            false => format!("{text}.movable(!({condition}))"),
        }
    };
    let (one, other) = (rule("one"), rule("other"));
    let row = rows_of(random.below(7), one, other);
    format!(
        "component Page {{\nstate rows: [int] = []\nstate a = 0\nstate b = 0\n{open}\nfor r, i in rows key r % 50 {{\n{row}\n}}.onMove {{ e =>\nlet end = e.before == nil ? rows.count() : rows.findIndex(r => r % 50 == e.before)\nrows.move(from: rows.findIndex(r => r % 50 == e.key), before: end)\n}}\n{close}\n}}\n"
    )
}

fn rows_of(kind: usize, one: String, other: String) -> String {
    match kind {
        0 | 1 => one,
        2 => format!("if r % 3 == b {{ {one} }} else {{ {other} }}"),
        3 => format!("if r % 4 != b {{ {one} }}"),
        4 => format!("let far = r + b\n{}", one.replace("r ==", "far ==").replace("r %", "far %")),
        5 => format!("{one}\n{other}"),
        _ => format!("{one}\nHStack {{ {other} }}\nfor k in range(2) {{ {other} }}"),
    }
}

#[test]
fn random_rows_say_the_moves_that_are_worked_out_anew() {
    random_rows_move(page_with_rules);
}

#[test]
fn random_rows_of_an_old_page_say_the_moves_that_are_worked_out_anew() {
    random_rows_move(old_page_with_rules);
}

fn random_rows_move(write: impl Fn(&mut Random) -> String) {
    let give = |page: &mut Page, name: &str, value: Value| {
        let slot = page.view.slot(name).unwrap();
        page.view.set(slot, value);
    };
    let listed = |rows: &[i64]| Value::list(rows.iter().map(|&r| Value::Int(r)).collect());
    let seed = setting("LOOM_RULED_SEED", 1);
    for seed in seed..seed + setting("LOOM_RULED_ROUNDS", 100) {
        let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let source = write(&mut random);
        println!("seed {seed}\n{source}");
        let mut page = Page::open(&source, SIZE);
        give(&mut page, "rows", listed(&(0..random.below(40) as i64).collect::<Vec<_>>()));
        page.step();
        for _ in 0..30 {
            let mut rows = order(&page);
            let (x, y) = (20.0 + random.below(200) as f64, 20.0 + random.below(300) as f64);
            let pointer = Pointer { clicks: 1, x, y, time: page.now, ..Pointer::default() };
            match random.below(8) {
                0 => give(&mut page, "a", Value::Int(random.below(40) as i64)),
                1 => give(&mut page, "b", Value::Int(random.below(4) as i64)),
                2 if !rows.is_empty() => {
                    let at = random.below(rows.len());
                    rows[at] += 50;
                    give(&mut page, "rows", listed(&rows));
                }
                3 => {
                    let at = random.below(rows.len() + 1);
                    let next = (0..50).find(|n| rows.iter().all(|r| r % 50 != *n));
                    rows.splice(at..(at + random.below(3)).min(rows.len()), next);
                    give(&mut page, "rows", listed(&rows));
                }
                4 => {
                    page.view.pointer(&Pointer { action: DOWN, ..pointer });
                    page.view.pointer(&Pointer { action: MOVE, x: x + 10.0, y: y + 10.0, ..pointer });
                }
                5 => {
                    page.view.pointer(&Pointer { action: pointer::UP, ..pointer });
                }
                _ => {
                    let list = page.view.drawing().unwrap().entries()[0].id;
                    let by = random.below(30) as f64 * 40.0;
                    page.view.scrolled(list, by, by);
                }
            }
            for _ in 0..3 {
                page.step();
            }
        }
    }
}

#[test]
fn random_moves_go_where_a_plain_list_goes() {
    let mut random = Random(setting("LOOM_FUZZED_SEED", 0x9E37_79B9_7F4A_7C15));
    let row = "if r != nothing { HStack(spacing: 8) { Text(\"\\(r)\") }.frame(height: 40).onTap { }.id(\"r\\(r)\").movable(r != locked) }";
    for _ in 0..setting("LOOM_FUZZED_ROUNDS", 60) {
        let (open, close, down, up) = [
            ("ScrollView { List(spacing: 8) {", "} }", DOWN_KEY, UP),
            ("VStack(spacing: 8, alignment: .center) {", "}", DOWN_KEY, UP),
            ("HStack(spacing: 8) {", "}", RIGHT, LEFT),
            ("ScrollView(.horizontal) { List(.horizontal, spacing: 8) {", "} }", RIGHT, LEFT),
        ][random.below(4)];
        let mut page = page(&format!("state nothing = 0\n{open} for r in rows {{ {row} }}{QUIETLY} {close}"));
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

#[test]
fn space_and_return_flip_a_row_that_is_a_control_which_tab_passes() {
    for control in ["Toggle($off)", "CheckBox($off)"] {
        let row = format!("{control}.focusable(false).frame(width: 300, height: 40).id(\"r\\(r)\")");
        let mut page = between(&format!("VStack {{ for r in rows {{ {row} }}{MOVES} }}"));
        assert_eq!(super::focus::around(&mut page), ["before", "after"], "{control}");
        focus_on(&mut page, "r2");
        for (key, off) in [("space", "true"), ("return", "false")] {
            assert_eq!((page.key(key), page.get("off")), (Taken::Used, off.into()), "{control}, {key}");
        }
    }
}
