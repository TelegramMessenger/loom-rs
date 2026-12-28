use loom_page::keys::Taken;
use loom_page::pointer::{CANCEL, DOWN, FOCUSES, MOUSE, MOVE, Pointer, RIGHT, TOUCH, UP};
use loom_page::view::{To, WHOLE};
use loom_page::{Value, json};

use crate::page::Page;

const PEN: u32 = 2;
const SIZE: (f64, f64) = (400.0, 600.0);

const PAGE: &str = r#"component Page {
    state log: [string] = []
    state level = 0.5
    state on = false
    state color = 1
    state name = ""

    ScrollView {
        VStack(spacing: 8, alignment: .center) {
            Button("First").onTap { log.append("first") }.id("first")
            Slider($level, step: 0.1).frame(width: 200, height: 20).id("slider")
            CheckBox($on).id("check")
            Text { Span("the terms").link("https://a.b") }.id("text")
            ComboBox($color) {
                Option(0) { Text("Red") }
                Option(1) { Text("Green") }
                Option(2) { Text("Blue") }
            }.frame(width: 200, height: 30).id("combo")
            TextField($name, placeholder: "Name")
                .frame(width: 200, height: 22)
                .onFocus { e => log.append("\(e.focused)") }
                .id("name")
            Rectangle().frame(width: 200, height: 40).id("empty")
            Button("Last").onTap { log.append("last") }.id("last")
            Rectangle().frame(width: 200, height: 2000)
        }
    }.id("page").onLink { url => log.append(url) }
}
"#;

fn set(page: &mut Page, name: &str, value: &str) {
    let slot = page.view.slot(name).unwrap();
    page.view.set(slot, json::read(value.as_bytes(), 1 << 16, 8, false).unwrap());
    page.update();
}

pub fn middle(page: &mut Page, id: &str) -> (f64, f64) {
    let c = page.view.corners(page.id(id), page.now).unwrap();
    ((c[0].0 + c[2].0) / 2.0, (c[0].1 + c[2].1) / 2.0)
}

fn point(page: &mut Page, action: u32, button: u32, at: (f64, f64)) -> u32 {
    point_with(page, MOUSE, action, button, at)
}

pub fn touch(page: &mut Page, action: u32, at: (f64, f64)) -> u32 {
    point_with(page, TOUCH, action, 0, at)
}

fn point_with(page: &mut Page, kind: u32, action: u32, button: u32, (x, y): (f64, f64)) -> u32 {
    page.now += 0.01;
    let p = Pointer { kind, action, button, clicks: 1, x, y, time: page.now, ..Pointer::default() };
    page.view.advance(page.now);
    let flags = page.view.pointer(&p).flags;
    page.give_keyboard(flags);
    page.update();
    flags
}

fn click_with(page: &mut Page, button: u32, id: &str) -> u32 {
    let at = middle(page, id);
    let flags = point(page, DOWN, button, at);
    point(page, UP, button, at);
    flags
}

pub fn click(page: &mut Page, id: &str) -> u32 {
    click_with(page, 0, id)
}

fn number(page: &Page, name: &str) -> f64 {
    page.view.slots()[page.view.slot(name).unwrap()].as_double().unwrap()
}

#[test]
fn the_arrows_move_a_slider_that_was_dragged() {
    let mut page = Page::open(PAGE, SIZE).find_links();
    let (x, y) = middle(&mut page, "slider");
    point(&mut page, DOWN, 0, (x, y));
    assert_eq!(page.focus(), "slider", "from the press on");
    let slider = page.id("slider");
    page.view.changed(slider, Value::Double(0.7), false).unwrap();
    point(&mut page, MOVE, 0, (x + 40.0, y));
    point(&mut page, UP, 0, (x + 40.0, y));
    assert_eq!(page.key("right"), Taken::Used);
    assert!((number(&page, "level") - 0.8).abs() < 1e-9);
    page.key("left");
    page.key("left");
    assert!((number(&page, "level") - 0.6).abs() < 1e-9);
}

#[test]
fn a_press_brings_the_focus_and_scrolls_nothing() {
    let mut page = Page::open(PAGE, (400.0, 120.0));
    let scroll = page.id("page");
    page.view.scrolled(scroll, 10.0, 10.0);
    page.update();
    page.took();
    click(&mut page, "first");
    assert_eq!(page.focus(), "first");
    assert!(page.took().is_empty(), "the button is cut off at the top and stays so");
    click(&mut page, "first");
    page.view.focus(To::Pressed);
    assert!(!page.view.needs_update(), "it has the focus already");
}

#[test]
fn the_app_can_leave_the_keyboard_where_it_is() {
    let mut page = Page::open(PAGE, SIZE).find_links();
    page.key("tab");
    let (x, y) = middle(&mut page, "check");
    for action in [DOWN, UP] {
        page.view.pointer(&Pointer { action, clicks: 1, x, y, time: page.now, ..Pointer::default() });
    }
    page.update();
    assert_eq!(page.focus(), "first");
    assert_eq!(page.key("escape"), Taken::Used, "the focus is still the keyboard's");
}

#[test]
fn escape_after_a_click_is_the_app_s() {
    let mut page = Page::open(PAGE, SIZE).find_links();
    for id in ["slider", "check", "empty"] {
        page.key("tab");
        click(&mut page, id);
        assert_eq!(page.key("escape"), Taken::Unused, "{id}");
        assert_ne!(page.focus(), "", "{id} loses nothing");
    }
    click(&mut page, "slider");
    page.key("right");
    assert_eq!(page.key("escape"), Taken::Unused, "the focus is still where the click put it");
    page.key("tab");
    assert_eq!((page.key("escape"), page.focus().as_str()), (Taken::Used, ""));
    assert_eq!(page.key("escape"), Taken::Unused);
}

#[test]
fn a_page_hears_escape_after_a_click() {
    let source = r#"component Page {
    state open = true

    Button("One").onTap { }.id("one").onKey("Escape", when: open) { open = false }
}"#;
    let mut page = Page::open(source, SIZE);
    click(&mut page, "one");
    assert_eq!((page.key("escape"), page.get("open").as_str()), (Taken::Used, "false"));
    assert_eq!((page.key("escape"), page.focus().as_str()), (Taken::Unused, "one"));
}

#[test]
fn space_presses_what_was_clicked_and_the_other_keys_go_on_as_before() {
    let mut page = Page::open(PAGE, SIZE).find_links();
    let mut before = Vec::new();
    for key in ["up", "down", "left", "right", "pageDown", "pageUp", "end", "home"] {
        before.push((key, page.key(key), page.took()));
    }
    for id in ["first", "check", "text"] {
        click(&mut page, id);
        page.took();
        for (key, taken, did) in &before {
            assert_eq!((page.key(key), &page.took()), (*taken, did), "{key} after a click on {id}");
        }
    }
    set(&mut page, "log", "[]");
    click(&mut page, "first");
    page.key("space");
    click(&mut page, "check");
    page.key("space");
    assert_eq!(page.get("on"), "true");
    click(&mut page, "text");
    assert_eq!(page.focus(), "text:0");
    page.key("return");
    assert_eq!(page.get("log"), r#"["first" "first" "https://a.b" "https://a.b"]"#);
}

#[test]
fn tab_goes_on_from_what_was_clicked() {
    let mut page = Page::open(PAGE, SIZE).find_links();
    click(&mut page, "check");
    page.key("tab");
    assert_eq!(page.focus(), "text:0");
    click(&mut page, "check");
    page.key("shift+tab");
    assert_eq!(page.focus(), "slider");
    click(&mut page, "empty");
    assert_eq!(page.focus(), "slider", "nothing there takes it");
    page.key("tab");
    assert_eq!(page.focus(), "last");
}

#[test]
fn a_right_click_focuses_like_a_left_one() {
    let mut page = Page::open(PAGE, SIZE).find_links();
    assert_ne!(click_with(&mut page, RIGHT, "check") & FOCUSES, 0);
    assert_eq!(page.focus(), "check");
}

#[test]
fn a_click_takes_the_keyboard_from_a_field() {
    for (id, then) in [("check", "check"), ("empty", "")] {
        let mut page = Page::open(PAGE, SIZE).find_links();
        let name = page.id("name");
        page.view.focus(To::Item(name, WHOLE));
        page.keyboard = name;
        page.update();
        click(&mut page, id);
        assert_eq!((page.focus().as_str(), page.keyboard), (then, 0));
        assert_eq!(page.get("log"), r#"["true" "false"]"#);
        assert!(page.moved.is_empty(), "the app moved the keyboard itself");
        page.key("tab");
        assert_eq!(page.focus(), if id == "check" { "text:0" } else { "last" });
    }
}

#[test]
fn a_button_can_leave_the_keyboard_with_a_field() {
    let source = r#"component Page {
    state name = ""

    VStack(spacing: 8, alignment: .center) {
        TextField($name, placeholder: "Name").id("name")
        Button("Bold").onTap { }.focusable(false).id("bold")
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    let name = page.id("name");
    page.view.focus(To::Item(name, WHOLE));
    page.keyboard = name;
    page.update();
    assert_eq!(click(&mut page, "bold") & FOCUSES, 0);
    assert_eq!((page.focus().as_str(), page.keyboard), ("name", name));
}

#[test]
fn a_clicked_combo_box_opens_and_then_takes_the_arrows() {
    let mut page = Page::open(PAGE, SIZE).find_links();
    click(&mut page, "combo");
    assert_eq!(page.focus(), "combo");
    page.took();
    page.key("return");
    assert!(page.took().iter().any(|e| e.starts_with("Choose")));
    page.key("down");
    assert_eq!(page.get("color"), "2");
}

const ROWS: &str = r#"component Page(rows: [int] = []) {
    state log: [string] = []

    VStack(alignment: .center) {
        Button("Top").onTap { }.frame(height: 40).id("top")
        ScrollView {
            List {
                for r in rows key r {
                    HStack(spacing: 8) {
                        Text("row \(r)")
                        Rectangle().frame(width: 40, height: 20).id("part\(r)")
                    }
                    .justify(.center)
                    .frame(width: 300, height: 40)
                    .onTap { log.append("\(r)") }
                    .onFocus { e => log.append("\(r) \(e.focused)") }
                    .id("r\(r)")
                }
            }
        }.frame(height: 320).id("list")
        Button("Bottom").onTap { }.frame(height: 40).id("bottom")
    }.justify(.center)
}
"#;

#[test]
fn the_arrows_go_on_from_a_clicked_row() {
    let mut page = Page::open(ROWS, (300.0, 400.0));
    page.give_rows("rows", (0..1000).collect());
    let list = page.id("list");
    page.view.scrolled(list, 8000.0, 8000.0);
    page.update();
    click(&mut page, "part203");
    assert_eq!(page.focus(), "r203", "what was clicked is in the row");
    page.key("down");
    assert_eq!(page.focus(), "r204");
    click(&mut page, "r201");
    page.key("up");
    assert_eq!(page.focus(), "r200");
    click(&mut page, "r202");
    assert_eq!(page.view.stops().len(), 3, "the list is one stop");
    page.key("tab");
    assert_eq!(page.focus(), "bottom");
    page.key("shift+tab");
    assert_eq!(page.focus(), "r202");
    page.key("shift+tab");
    assert_eq!(page.focus(), "top");
}

#[test]
fn a_clicked_row_keeps_the_focus_off_the_screen_and_gives_it_to_its_neighbour() {
    let mut page = Page::open(ROWS, (300.0, 400.0));
    page.give_rows("rows", (0..1000).collect());
    click(&mut page, "r3");
    assert_eq!(page.get("log"), r#"["3 true" "3"]"#);
    let list = page.id("list");
    page.view.scrolled(list, 8000.0, 8000.0);
    page.update();
    assert_eq!(page.focus(), "r3");
    page.edit_rows(3, 1, &[]);
    page.update();
    assert_eq!(page.focus(), "r4");
    assert_eq!(page.key("escape"), Taken::Unused, "it still came by a click");
    assert_eq!(page.focus(), "r4");
}

#[test]
fn a_dragged_row_has_the_focus_and_keeps_it_where_it_lands() {
    let source = r#"component Page {
    state rows = [1, 2, 3, 4]

    VStack(alignment: .center) {
        for r in rows {
            Text("row \(r)").frame(width: 200, height: 40).onTap { }.id("row\(r)")
        }
        .onMove { e =>
            rows.move(
                from: rows.findIndex(item => item == e.key),
                before: e.before == nil ? rows.count() : rows.findIndex(item => item == e.before)
            )
        }
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    let (x, y) = middle(&mut page, "row1");
    point(&mut page, DOWN, 0, (x, y));
    point(&mut page, MOVE, 0, (x, y + 10.0));
    point(&mut page, MOVE, 0, (x, y + 90.0));
    assert_eq!(page.focus(), "row1");
    point(&mut page, UP, 0, (x, y + 90.0));
    assert_eq!((page.get("rows").as_str(), page.focus().as_str()), ("[2 3 1 4]", "row1"));
    page.key("tab");
    assert_eq!(page.focus(), "row4", "Tab goes on from its new place");

    let (x, y) = middle(&mut page, "row2");
    point(&mut page, DOWN, 0, (x, y));
    point(&mut page, MOVE, 0, (x, y + 50.0));
    assert_eq!(page.key("escape"), Taken::Used, "it cancels the drag");
    point(&mut page, UP, 0, (x, y + 50.0));
    assert_eq!((page.get("rows").as_str(), page.focus().as_str()), ("[2 3 1 4]", "row2"));
    assert_eq!(page.key("escape"), Taken::Unused);
}

#[test]
fn a_page_that_moves_the_focus_on_a_press_has_the_last_word() {
    let source = r#"component Page {
    VStack(spacing: 8, alignment: .center) {
        Button("Go").onPress { e => if e.down { ui.focus("there") } }.id("go")
        Button("Back").onPress { e => if e.down { ui.unfocus() } }.id("back")
        Button("There").onTap { }.id("there")
    }.justify(.center)
}
"#;
    let mut page = Page::open(source, SIZE);
    click(&mut page, "go");
    assert_eq!(page.focus(), "there");
    click(&mut page, "back");
    assert_eq!(page.focus(), "");
}

#[test]
fn the_focus_goes_to_what_the_press_acts_on_and_not_to_what_lies_over_it() {
    let source = r#"component Page {
    state log: [string] = []
    state level = 0.5

    VStack(spacing: 10, alignment: .center) {
        Button("A").onTap { log.append("a") }.id("a")
        ZStack {
            Button("B").onTap { log.append("b") }.frame(width: 100, height: 40).id("b")
            Rectangle().frame(width: 20, height: 20).id("over")
        }
        ZStack {
            Slider($level, step: 0.1).frame(width: 100, height: 20).id("slider")
            Rectangle().frame(width: 10, height: 10).id("dot")
        }
        ZStack {
            Text { Span("the terms").link("https://a.b") }.id("text")
            Rectangle().frame(width: 20, height: 10).id("mark")
        }
        HStack(spacing: 8) {
            Rectangle().frame(width: 20, height: 20).id("inside")
            Button("C").onTap { }.id("c")
        }.onTap { log.append("row") }.id("row")
    }.justify(.center)
}"#;
    for kind in [MOUSE, TOUCH, PEN] {
        for (on, then) in [("over", "b"), ("dot", "slider"), ("mark", "text:0"), ("inside", "row"), ("c", "c")] {
            let mut page = Page::open(source, SIZE).find_links();
            click(&mut page, "a");
            let at = middle(&mut page, on);
            point_with(&mut page, kind, DOWN, 0, at);
            point_with(&mut page, kind, UP, 0, at);
            assert_eq!(page.focus(), then, "{kind} on {on}");
        }
    }
    let mut page = Page::open(source, SIZE);
    click(&mut page, "a");
    click(&mut page, "over");
    page.press("space");
    page.release("space");
    assert_eq!(page.get("log"), r#"["a" "b" "b"]"#);
    click_with(&mut page, RIGHT, "a");
    click_with(&mut page, RIGHT, "over");
    assert_eq!(page.focus(), "b");
}

#[test]
fn a_press_on_what_lies_over_a_field_edits_the_field() {
    let source = r#"component Page {
    state log: [bool] = []
    state name = ""

    VStack(spacing: 10, alignment: .center) {
        ZStack(alignment: .bottom) {
            TextField($name, placeholder: "Name")
                .padding(bottom: 7)
                .frame(width: 200, height: 32)
                .onFocus { e => log.append(e.focused) }
                .id("name")
            Rectangle().frame(width: 200, height: 2).id("line")
        }
        TextField($name, placeholder: "Other").id("other")
        Button("A").onTap { }.id("a")
    }.justify(.center)
}"#;
    for kind in [MOUSE, TOUCH, PEN] {
        for before in ["name", "other", "a", ""] {
            let mut page = Page::open(source, SIZE);
            if !before.is_empty() {
                let id = page.id(before);
                page.view.focus(To::Item(id, WHOLE));
                page.keyboard = page.takes_keyboard(id);
                page.update();
            }
            let at = middle(&mut page, "line");
            point_with(&mut page, kind, DOWN, 0, at);
            point_with(&mut page, kind, UP, 0, at);
            assert_eq!((page.focus().as_str(), page.keyboard), ("name", page.id("name")), "{kind} from {before}");
            assert!(page.get("log").ends_with("true]"), "{kind} from {before}: {}", page.get("log"));
        }
    }
}

#[test]
fn a_press_that_uncovers_a_text_leaves_the_button_below_it_alone() {
    let source = r#"component Page {
    state log: [string] = []

    VStack(spacing: 10, alignment: .center) {
        Button("A").onTap { }.id("a")
        ZStack {
            Button("Under").onTap { log.append("under") }.frame(width: 200, height: 30).id("under")
            Text { Span("some words that hide").spoiler() }.id("hidden")
        }
    }.justify(.center)
}"#;
    for kind in [MOUSE, TOUCH, PEN] {
        let mut page = Page::open(source, SIZE).find_links();
        click(&mut page, "a");
        let at = middle(&mut page, "hidden");
        point_with(&mut page, kind, DOWN, 0, at);
        point_with(&mut page, kind, UP, 0, at);
        assert_eq!((page.focus().as_str(), page.get("log").as_str()), ("a", "[]"), "{kind}");
    }
}

#[test]
fn tab_goes_on_as_before_in_an_app_that_never_tells_of_the_press() {
    let source = r#"component Page {
    VStack(spacing: 10, alignment: .center) {
        Button("A").onTap { }.id("a")
        ZStack {
            Button("B").onTap { }.frame(width: 100, height: 40).id("b")
            Rectangle().frame(width: 20, height: 20).id("over")
        }
        Button("C").onTap { }.id("c")
    }.justify(.center)
}"#;
    for (tells, key, then) in
        [(false, "shift+tab", "b"), (false, "tab", "c"), (true, "shift+tab", "a"), (true, "tab", "c")]
    {
        let mut page = Page::open(source, SIZE);
        let (x, y) = middle(&mut page, "over");
        let flags = page.view.pointer(&Pointer { action: DOWN, clicks: 1, x, y, ..Pointer::default() }).flags;
        page.view.pointer(&Pointer { action: UP, clicks: 1, x, y, ..Pointer::default() });
        if tells {
            page.give_keyboard(flags);
        }
        page.update();
        page.key(key);
        assert_eq!(page.focus(), then, "{key}, tells {tells}");
    }
}

#[test]
fn another_button_looks_at_its_own_place_while_the_left_one_is_down() {
    let mut page = Page::open(PAGE, SIZE).find_links();
    let (text, check) = (middle(&mut page, "text"), middle(&mut page, "check"));
    point(&mut page, DOWN, 0, text);
    assert_eq!(page.focus(), "text:0");
    point(&mut page, DOWN, RIGHT, check);
    assert_eq!(page.focus(), "check");
}

#[test]
fn escape_stays_the_app_s_when_the_page_is_replaced() {
    let mut page = Page::open(PAGE, SIZE).find_links();
    click(&mut page, "check");
    page.reload(PAGE);
    assert_eq!((page.focus().as_str(), page.key("escape")), ("check", Taken::Unused));
}

#[test]
fn what_was_turned_away_since_the_press_takes_no_focus() {
    let source = r#"component Page {
    state at = 0

    VStack(spacing: 8, alignment: .center) {
        Button("First").onTap { }.id("first")
        Pager($at) {
            Button("One").onTap { }.id("one")
            Button("Two").onTap { }.id("two")
        }.frame(width: 300, height: 150)
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    page.key("tab");
    let (x, y) = middle(&mut page, "one");
    let flags = page.view.pointer(&Pointer { action: DOWN, clicks: 1, x, y, ..Pointer::default() }).flags;
    let at = page.view.slot("at").unwrap();
    page.view.set(at, Value::Int(1));
    page.update();
    assert_eq!(page.give_keyboard(flags), 0);
    assert_eq!(page.focus(), "first");
}

#[test]
fn a_finger_moves_the_focus_when_it_taps_and_not_when_it_scrolls() {
    let mut page = Page::open(PAGE, SIZE).find_links();
    page.key("tab");
    let at = middle(&mut page, "check");
    for (last, then) in [(CANCEL, "first"), (UP, "check")] {
        assert_eq!(touch(&mut page, DOWN, at) & FOCUSES, 0);
        assert_eq!(page.focus(), "first", "it may go on to scroll");
        assert_eq!(touch(&mut page, MOVE, (at.0 + 1.0, at.1)) & FOCUSES, 0);
        assert_eq!(page.focus(), "first");
        assert_eq!(touch(&mut page, last, at) & FOCUSES != 0, last == UP);
        assert_eq!(page.focus(), then);
        assert_eq!(page.key("escape"), if last == UP { Taken::Unused } else { Taken::Used });
        page.view.focus(To::First);
        page.update();
    }
    let empty = middle(&mut page, "empty");
    touch(&mut page, DOWN, at);
    touch(&mut page, UP, empty);
    assert_eq!(page.focus(), "first", "it was up somewhere else");
}

#[test]
fn a_pen_moves_the_focus_on_its_press_as_the_mouse_does() {
    let mut page = Page::open(PAGE, SIZE).find_links();
    let at = middle(&mut page, "check");
    point_with(&mut page, PEN, DOWN, 0, at);
    assert_eq!(page.focus(), "check");
    point_with(&mut page, PEN, CANCEL, 0, at);
    assert_eq!(page.focus(), "check");
}

#[test]
fn a_finger_that_held_something_leaves_the_focus_when_it_is_up() {
    let source = r#"component Page {
    state log: [string] = []

    VStack(spacing: 8, alignment: .center) {
        Button("First").onTap { }.id("first")
        Rectangle()
            .frame(width: 100, height: 40)
            .onTap { log.append("tap") }
            .onLongPress { log.append("held") }
            .id("holds")
        Rectangle().frame(width: 100, height: 40).onTap { log.append("late") }.id("taps")
    }.justify(.center)
}"#;
    for (kind, then) in [(TOUCH, "first"), (PEN, "holds")] {
        let mut page = Page::open(source, SIZE);
        page.key("tab");
        let at = middle(&mut page, "holds");
        point_with(&mut page, kind, DOWN, 0, at);
        page.now += 1.0;
        page.update();
        point_with(&mut page, kind, UP, 0, at);
        assert_eq!((page.focus().as_str(), page.get("log").as_str()), (then, r#"["held"]"#));
        let at = middle(&mut page, "taps");
        point_with(&mut page, kind, DOWN, 0, at);
        page.now += 1.0;
        page.update();
        point_with(&mut page, kind, UP, 0, at);
        assert_eq!((page.focus().as_str(), page.get("log").as_str()), ("taps", r#"["held" "late"]"#), "a slow tap");
    }
}

#[test]
fn a_scroll_tells_a_page_nothing_of_the_focus() {
    let mut page = Page::open(ROWS, (300.0, 400.0));
    page.give_rows("rows", (0..1000).collect());
    let at = middle(&mut page, "r3");
    touch(&mut page, DOWN, at);
    touch(&mut page, MOVE, (at.0, at.1 - 2.0));
    touch(&mut page, CANCEL, (at.0, at.1 - 4.0));
    assert_eq!((page.get("log").as_str(), page.focus().as_str()), ("[]", ""));
    touch(&mut page, DOWN, at);
    touch(&mut page, UP, at);
    assert_eq!((page.get("log").as_str(), page.focus().as_str()), (r#"["3" "3 true"]"#, "r3"));
    page.key("down");
    assert_eq!(page.focus(), "r4");
}

#[test]
fn a_finger_that_drags_a_control_brings_it_the_focus() {
    let mut page = Page::open(PAGE, SIZE).find_links();
    let (x, y) = middle(&mut page, "slider");
    touch(&mut page, DOWN, (x, y));
    let (slider, check) = (page.id("slider"), page.id("check"));
    page.view.changed(check, Value::Bool(true), false).unwrap();
    assert_eq!(page.focus(), "", "another control changed");
    page.view.changed(slider, Value::Double(0.7), false).unwrap();
    touch(&mut page, MOVE, (x + 40.0, y));
    assert_eq!(page.focus(), "slider");
    touch(&mut page, UP, (x + 40.0, y + 300.0));
    page.key("right");
    assert!((number(&page, "level") - 0.8).abs() < 1e-9);

    let mut page = Page::open(PAGE, SIZE).find_links();
    touch(&mut page, DOWN, (x, y));
    page.view.changed(slider, Value::Double(0.7), true).unwrap();
    assert_ne!(touch(&mut page, UP, (x, y)) & FOCUSES, 0);
    assert_eq!(page.focus(), "slider", "a tap that moved the slider");

    let source = r#"component Page {
    state log: [string] = []

    Rectangle()
        .frame(width: 100, height: 40)
        .onTap { }
        .onDrag { log.append("drag") }
        .onFocus { e => log.append("\(e.focused)") }
        .id("knob")
}
"#;
    let mut page = Page::open(source, SIZE);
    let (x, y) = middle(&mut page, "knob");
    touch(&mut page, DOWN, (x, y));
    assert_eq!(page.focus(), "");
    touch(&mut page, MOVE, (x + 20.0, y));
    assert_eq!((page.focus().as_str(), page.get("log").as_str()), ("knob", r#"["drag" "true"]"#));
}

#[test]
fn a_field_keeps_the_keyboard_until_a_finger_taps() {
    let source = r#"component Page {
    state log: [string] = []
    state name = ""

    VStack(spacing: 8, alignment: .center) {
        TextField($name, placeholder: "Name")
            .frame(width: 200, height: 22)
            .onFocus { e => log.append("\(e.focused)") }
            .id("name")
        TextField($name, placeholder: "Other").frame(width: 200, height: 22).id("other")
        Rectangle()
            .frame(width: 100, height: 40)
            .onTap { log.append("tap") }
            .onLongPress { log.append("held") }
            .id("row")
        Rectangle().frame(width: 100, height: 40).id("empty")
    }.justify(.center)
}
"#;
    let mut page = Page::open(source, SIZE);
    let name = page.id("name");
    page.view.focus(To::Item(name, WHOLE));
    page.keyboard = name;
    page.update();
    let edits = |page: &Page, log: &str| {
        assert_eq!((page.focus().as_str(), page.keyboard, page.get("log").as_str()), ("name", name, log));
        assert!(page.moved.is_empty());
    };
    for id in ["row", "empty"] {
        let at = middle(&mut page, id);
        for (action, to) in [(DOWN, at), (MOVE, (at.0, at.1 - 3.0)), (CANCEL, (at.0, at.1 - 6.0))] {
            assert_eq!(touch(&mut page, action, to) & FOCUSES, 0, "it goes on to scroll");
            edits(&page, r#"["true"]"#);
        }
    }
    let row = middle(&mut page, "row");
    touch(&mut page, DOWN, row);
    page.now += 1.0;
    page.update();
    assert_eq!(touch(&mut page, UP, row) & FOCUSES, 0);
    edits(&page, r#"["true" "held"]"#);

    for id in ["name", "other"] {
        let at = middle(&mut page, id);
        assert_eq!((touch(&mut page, DOWN, at) | touch(&mut page, UP, at)) & FOCUSES, 0, "the app's field takes it");
        edits(&page, r#"["true" "held"]"#);
    }
    let other = page.id("other");
    page.view.focus(To::Item(other, WHOLE));
    page.keyboard = other;
    page.update();
    assert_eq!((page.focus().as_str(), page.get("log").as_str()), ("other", r#"["true" "held" "false"]"#));

    touch(&mut page, DOWN, row);
    assert_eq!((page.focus().as_str(), page.keyboard), ("other", other));
    assert_ne!(touch(&mut page, UP, row) & FOCUSES, 0);
    assert_eq!((page.focus().as_str(), page.keyboard), ("row", 0));
    assert_eq!(page.get("log"), r#"["true" "held" "false" "tap"]"#);
}

#[test]
fn a_finger_on_what_lies_over_a_control_focuses_the_control() {
    let source = r#"component Page {
    state log: [string] = []
    state level = 0.5

    VStack(spacing: 20, alignment: .center) {
        ZStack {
            Slider($level).frame(width: 200, height: 20).id("slider")
            Rectangle().frame(width: 20, height: 20).id("dot")
        }
        ZStack {
            Button("B").onTap { log.append("b") }.frame(width: 200, height: 40).id("b")
            Rectangle().frame(width: 20, height: 20).id("over")
        }
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    let ((x, y), slider) = (middle(&mut page, "dot"), page.id("slider"));
    touch(&mut page, DOWN, (x, y));
    page.view.changed(slider, Value::Double(0.7), true).unwrap();
    touch(&mut page, UP, (x + 40.0, y + 200.0));
    assert_eq!(page.focus(), "slider");

    let mut page = Page::open(source, SIZE);
    let (x, y) = middle(&mut page, "over");
    touch(&mut page, DOWN, (x, y));
    touch(&mut page, MOVE, (x + 14.0, y));
    touch(&mut page, UP, (x + 14.0, y));
    assert_eq!((page.focus().as_str(), page.get("log").as_str()), ("b", r#"["b"]"#));
}

#[test]
fn a_finger_asks_for_the_keyboard_once_and_only_for_its_own_view() {
    let source = r#"component Page {
    state name = ""
    state level = 0.5
    state on = false

    VStack(spacing: 8, alignment: .center) {
        TextField($name, placeholder: "Name").frame(width: 200, height: 22).id("name")
        Slider($level).frame(width: 200, height: 20).id("slider")
        CheckBox($on).id("check")
        Rectangle().frame(width: 100, height: 40).onTap { }.onDrag { }.id("knob")
        Rectangle()
            .frame(width: 100, height: 40)
            .onTap { }
            .onPress { e => if e.down { ui.focus("name") } }
            .onDrag { }
            .id("edits")
    }.justify(.center)
}
"#;
    let mut page = Page::open(source, SIZE);
    let asks = |page: &mut Page, action, at| touch(page, action, at) & FOCUSES != 0;
    let (x, y) = middle(&mut page, "knob");
    assert!(!asks(&mut page, DOWN, (x, y)));
    let moves = [5.0, 20.0, 40.0, 60.0].map(|by| {
        let p = Pointer { kind: TOUCH, action: MOVE, x: x + by, y, ..Pointer::default() };
        page.view.pointer(&p).flags & FOCUSES != 0
    });
    assert_eq!(moves.iter().filter(|m| **m).count(), 1, "{moves:?}");
    assert!(!asks(&mut page, UP, (x + 60.0, y)));

    let (slider, check) = (page.id("slider"), page.id("check"));
    let (x, y) = middle(&mut page, "slider");
    touch(&mut page, DOWN, (x, y));
    page.view.changed(check, Value::Bool(true), false).unwrap();
    assert!(!asks(&mut page, MOVE, (x, y + 2.0)), "another control changed");
    for last in [CANCEL, UP] {
        touch(&mut page, DOWN, (x, y));
        assert!(!asks(&mut page, last, (x, y + 300.0)));
        page.view.changed(slider, Value::Double(0.7), true).unwrap();
        assert!(!asks(&mut page, MOVE, (x, y)) && !asks(&mut page, UP, (x, y)), "it was over before the change");
    }

    let (x, y) = middle(&mut page, "edits");
    touch(&mut page, DOWN, (x, y));
    assert_eq!(page.focus(), "name");
    assert!(!asks(&mut page, MOVE, (x + 20.0, y)), "the page has moved the focus since");
    assert_eq!(page.focus(), "name");
}

#[test]
fn a_finger_s_press_that_the_app_s_own_element_took_never_asks() {
    let mut page = Page::open(PAGE, SIZE).find_links();
    let (x, y) = middle(&mut page, "check");
    let p = Pointer { kind: TOUCH, clicks: 1, x, y, ..Pointer::default() };
    assert_eq!(page.view.pointer(&Pointer { action: DOWN, taken: true, ..p }).flags & FOCUSES, 0);
    assert_eq!(page.view.pointer(&Pointer { action: UP, ..p }).flags & FOCUSES, 0);
}

#[test]
fn an_app_that_keeps_the_keyboard_after_a_tap_keeps_the_focus() {
    let mut page = Page::open(PAGE, SIZE).find_links();
    page.key("tab");
    let (x, y) = middle(&mut page, "last");
    let p = Pointer { kind: TOUCH, clicks: 1, x, y, ..Pointer::default() };
    assert_eq!(page.view.pointer(&Pointer { action: DOWN, ..p }).flags & FOCUSES, 0);
    assert_ne!(page.view.pointer(&Pointer { action: UP, ..p }).flags & FOCUSES, 0);
    page.update();
    assert_eq!((page.focus().as_str(), page.get("log").as_str()), ("first", r#"["last"]"#));
}

#[test]
fn a_tap_that_moves_the_focus_itself_has_the_last_word() {
    for does in [r#".onTap { ui.focus("name") }"#, r#".onPress { e => if e.down { ui.focus("name") } }"#] {
        let source = format!(
            r#"component Page {{
    state name = ""

    VStack(spacing: 8, alignment: .center) {{
        TextField($name, placeholder: "Name").frame(width: 200, height: 22).id("name")
        Button("Edit"){does}.id("edit")
    }}.justify(.center)
}}
"#
        );
        let mut page = Page::open(&source, SIZE);
        let at = middle(&mut page, "edit");
        touch(&mut page, DOWN, at);
        touch(&mut page, UP, at);
        assert_eq!((page.focus().as_str(), page.keyboard), ("name", page.id("name")), "{does}");
    }
}

#[test]
fn a_second_finger_ends_what_the_first_would_have_focused() {
    let mut page = Page::open(PAGE, SIZE).find_links();
    let (first, second) = (middle(&mut page, "first"), middle(&mut page, "check"));
    touch(&mut page, DOWN, first);
    let p = Pointer { kind: TOUCH, id: 1, action: DOWN, clicks: 1, x: second.0, y: second.1, ..Pointer::default() };
    assert_eq!(page.view.pointer(&p).flags & FOCUSES, 0);
    assert_eq!(touch(&mut page, UP, first) & FOCUSES, 0);
    assert_eq!(page.focus(), "");
    let flags = page.view.pointer(&Pointer { action: UP, ..p }).flags;
    page.give_keyboard(flags);
    page.update();
    assert_eq!(page.focus(), "check");
}

#[test]
fn nothing_is_focused_where_nothing_was_pressed() {
    let mut page = Page::open(PAGE, SIZE).find_links();
    assert_eq!(page.view.focus(To::Pressed), 0);
    assert_eq!(page.focus(), "");
    page.key("tab");
    assert_eq!(page.view.focus(To::Pressed), 0);
    assert_eq!((page.focus().as_str(), page.key("escape")), ("first", Taken::Used));
}

const MOVED: &str = r#"component Page(locked: int = 0) {
    state log: [string] = []
    state rows = [1, 2, 3, 4]
    state level = 0.5

    VStack(alignment: .center) {
        Button("Top").onTap { }.frame(width: 200, height: 40).id("top")
        for r in rows {
            HStack(spacing: 8) {
                Text("row \(r)")
                if r == 4 { Slider($level, step: 0.1).frame(width: 100, height: 20).id("slider") }
            }
            .justify(.center)
            .frame(width: 200, height: 40)
            .onTap { log.append("tap") }
            .id("row\(r)")
            .movable(r != locked)
        }
        .onMove { e =>
            rows.move(
                from: rows.findIndex(item => item == e.key),
                before: e.before == nil ? rows.count() : rows.findIndex(item => item == e.before)
            )
        }
    }.justify(.center).onMenu { log.append("menu") }
}"#;

#[test]
fn a_finger_that_lifts_a_row_or_opens_a_menu_leaves_the_focus_alone() {
    for (locked, last) in [("0", "up"), ("0", "cancel"), ("0", "escape"), ("0", "still"), ("1", "menu")] {
        let mut page = Page::open(MOVED, SIZE);
        set(&mut page, "locked", locked);
        page.key("tab");
        let (x, y) = middle(&mut page, "row1");
        touch(&mut page, DOWN, (x, y));
        page.now += 1.0;
        page.update();
        let away = if matches!(last, "still" | "menu") { 0.0 } else { 90.0 };
        let mut flags = touch(&mut page, MOVE, (x, y + away));
        if last == "escape" {
            assert_eq!(page.key("escape"), Taken::Used, "it cancels the drag");
            page.now += 1.0;
            page.update();
            flags |= touch(&mut page, MOVE, (x, y));
        }
        let back = if last == "escape" { 0.0 } else { away };
        flags |= touch(&mut page, if last == "cancel" { CANCEL } else { UP }, (x, y + back));
        assert_eq!((page.focus().as_str(), flags & FOCUSES), ("top", 0), "{last}");
        let (rows, log) = match last {
            "up" => ("[2 3 1 4]", "[]"),
            "still" | "menu" => ("[1 2 3 4]", r#"["menu"]"#),
            _ => ("[1 2 3 4]", "[]"),
        };
        assert_eq!((page.get("rows").as_str(), page.get("log").as_str()), (rows, log), "{last}");
        page.now += 1.0;
        page.update();
        let at = middle(&mut page, "row1");
        touch(&mut page, DOWN, at);
        touch(&mut page, UP, at);
        assert_eq!(page.focus(), "row1", "a tap still focuses it");
    }
}

#[test]
fn a_finger_that_lifts_a_row_by_its_handle_leaves_the_focus_alone() {
    let source = r#"component Page {
    state rows = [1, 2, 3, 4]

    VStack(alignment: .center) {
        Button("Top").onTap { }.frame(width: 200, height: 40).id("top")
        for r in rows {
            HStack(spacing: 8) {
                Rectangle().frame(width: 40, height: 40).moveHandle().id("handle\(r)")
                Text("row \(r)")
            }.justify(.center).frame(width: 200, height: 40).onTap { }.id("row\(r)")
        }
        .onMove { e =>
            rows.move(
                from: rows.findIndex(item => item == e.key),
                before: e.before == nil ? rows.count() : rows.findIndex(item => item == e.before)
            )
        }
    }.justify(.center)
}"#;
    for last in ["up", "cancel", "escape"] {
        let mut page = Page::open(source, SIZE);
        page.key("tab");
        let (x, y) = middle(&mut page, "handle1");
        touch(&mut page, DOWN, (x, y));
        let mut flags = touch(&mut page, MOVE, (x, y + 90.0));
        let end = if last == "escape" { y } else { y + 90.0 };
        if last == "escape" {
            assert_eq!(page.key("escape"), Taken::Used, "it cancels the drag");
            page.now += 1.0;
            page.update();
            flags |= touch(&mut page, MOVE, (x, y));
        }
        flags |= touch(&mut page, if last == "cancel" { CANCEL } else { UP }, (x, end));
        assert_eq!((page.focus().as_str(), flags & FOCUSES), ("top", 0), "{last}");
        assert_eq!(page.get("rows"), if last == "up" { "[2 3 1 4]" } else { "[1 2 3 4]" });
    }
}

#[test]
fn a_row_that_has_the_focus_keeps_it_while_a_finger_moves_it() {
    for last in [UP, CANCEL] {
        let mut page = Page::open(MOVED, SIZE);
        page.view.focus(To::Item(page.id("row1"), WHOLE));
        let (x, y) = middle(&mut page, "row1");
        touch(&mut page, DOWN, (x, y));
        page.now += 1.0;
        page.update();
        touch(&mut page, MOVE, (x, y + 90.0));
        assert_eq!(page.focus(), "row1");
        touch(&mut page, last, (x, y + 90.0));
        assert_eq!(page.focus(), "row1");
    }
}

#[test]
fn a_pen_that_lifts_a_row_has_moved_the_focus_on_its_press() {
    let mut page = Page::open(MOVED, SIZE);
    page.key("tab");
    let (x, y) = middle(&mut page, "row1");
    point_with(&mut page, PEN, DOWN, 0, (x, y));
    assert_eq!(page.focus(), "row1");
    page.now += 1.0;
    page.update();
    point_with(&mut page, PEN, MOVE, 0, (x, y + 90.0));
    point_with(&mut page, PEN, UP, 0, (x, y + 90.0));
    assert_eq!((page.get("rows").as_str(), page.focus().as_str()), ("[2 3 1 4]", "row1"));
}

#[test]
fn alt_shift_moves_the_row_of_a_clicked_slider_and_the_plain_keys_its_value() {
    let mut page = Page::open(MOVED, SIZE);
    click(&mut page, "slider");
    assert_eq!(page.focus(), "slider");
    for (key, level) in [("up", 0.6), ("down", 0.5), ("home", 0.0), ("end", 1.0)] {
        page.key(key);
        assert!((number(&page, "level") - level).abs() < 1e-9, "{key}");
    }
    page.key("option+shift+up");
    assert_eq!((page.get("rows").as_str(), number(&page, "level")), ("[1 2 4 3]", 1.0));
    assert_eq!(page.focus(), "slider");
    page.key("option+shift+down");
    page.key("option+shift+down");
    assert_eq!((page.get("rows").as_str(), number(&page, "level")), ("[1 2 3 4]", 1.0), "it can't go further");
}
