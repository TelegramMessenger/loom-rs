use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile};
use loom_page::drawing::Content;
use loom_page::keys::{Key, Taken};
use loom_page::pointer::{DOWN, FOCUSES, MOVE, Pointer, UP};
use loom_page::view::{Act, SELECTED, To};

use crate::act::{act, log, said};
use crate::focus::around;
use crate::page::Page;
use crate::pressed::{click, middle, touch};
use crate::reorder::{actions, set};
use crate::spoken::says;

const SIZE: (f64, f64) = (400.0, 600.0);

#[test]
fn a_click_can_leave_the_keyboard_where_it_is() {
    let source = r#"
state name = ""
VStack(spacing: 0) {
    ZStack { Rect().frame(width: 200, height: 100); Button("On") {}.id("on"); Text("plain").frame(width: 10, height: 10).offset(x: -90, y: 0).id("plain") }.takesFocus(false).id("panel")
    Button("Off") {}.takesFocus(false).id("off")
    Rect().frame(width: 50, height: 50).id("rest")
}
"#;
    let mut page = Page::open(source, SIZE);
    assert_eq!(click(&mut page, "plain") & FOCUSES, 0);
    assert_eq!(click(&mut page, "off") & FOCUSES, 0);
    assert_ne!(click(&mut page, "on") & FOCUSES, 0, "a control on the panel");
    assert_ne!(click(&mut page, "rest") & FOCUSES, 0);
    assert_eq!(around(&mut page), ["on", "off"], "Tab still reaches it");
}

#[test]
fn a_tap_on_the_press_that_moves_the_focus_has_the_last_word() {
    let source = r#"
import ui
VStack {
    TextField("Name").frame(width: 200, height: 22).id("name")
    Button("Go") { ui.focus("name") }.tapOnPress().id("go")
    Button("Back") { ui.returnFocus() }.tapOnPress().id("back")
}
"#;
    let mut page = Page::open(source, SIZE);
    click(&mut page, "go");
    assert_eq!(page.focus(), "name");
    click(&mut page, "back");
    assert_eq!(page.focus(), "");
    let at = middle(&mut page, "go");
    touch(&mut page, DOWN, at);
    touch(&mut page, UP, at);
    assert_eq!((page.focus().as_str(), page.keyboard), ("name", page.id("name")));
}

#[test]
fn a_page_hears_that_tab_goes_up_only_when_it_asks() {
    let body = r#"
import ui
state log = []
VStack { Button("One") {}.id("one"); Button("Two") {}.id("two") }
on key(name, mods) { log.append([name, mods]); if contains(mods, "shift") { ui.pass() } }
on keyUp(name) { log.append("up " + name) }
"#;
    let mut page = Page::open(body, SIZE);
    assert_eq!((page.key("tab"), page.focus().as_str(), page.get("log").as_str()), (Taken::Used, "one", "[]"));
    assert_eq!(page.key("ctrl+tab"), Taken::Unused, "the system's, or the app's");
    page.release("tab");
    assert_eq!(page.get("log"), "[]");

    let mut page = Page::open(&format!("meta takesTab = true{body}"), SIZE);
    assert_eq!((page.key("tab"), page.focus().as_str()), (Taken::Used, ""));
    page.release("tab");
    assert_eq!(page.get("log"), r#"[["tab" []] "up tab"]"#);
    assert_eq!((page.key("shift+tab"), page.focus().as_str()), (Taken::Used, "two"), "the page passed it");
    assert_eq!((page.key("ctrl+tab"), page.focus().as_str()), (Taken::Used, "two"));
    assert_eq!(page.key("space"), Taken::Used);
    assert!(page.get("log").ends_with(r#"["tab" ["ctrl"]]]"#), "the button had Space");

    let mut page = Page::open(&format!("meta takesTab = false{body}"), SIZE);
    assert_eq!((page.key("tab"), page.focus().as_str()), (Taken::Used, "one"));
}

#[test]
fn a_field_hears_whose_its_focus_is_and_whether_it_moves() {
    let source = r#"
state log = []
state name = ""
VStack {
    TextField("Name", text: $name).onFocus { log.append([focused, responder, animated]) }.id("name")
    Button("Next") {}.id("next")
}
"#;
    let mut page = Page::open(source, SIZE);
    page.key("tab");
    page.key("tab");
    assert_eq!(page.get("log"), "[[true true true] [false false true]]");
}

#[test]
fn the_app_gets_the_options_of_a_focus() {
    let source = r#"
import ui
state query = ""
VStack { Button("Close") {}.id("close"); SearchField("Search", text: $query).id("search") }
on shown() { ui.focus("search", ["caret": 2]) }
"#;
    let mut page = Page::open_with(source, SIZE, |view| {
        assert!(view.send("shown", &[]));
        view.update(1.0);
    });
    let (name, args) = page.moved.pop().unwrap();
    assert_eq!((name.as_str(), args.len()), ("search", 1));
}

#[test]
fn a_reader_s_press_of_a_switch_with_a_tap_only_turns_it() {
    let source = r#"state log = []
state on = false
Toggle(isOn: $on).accessibilityLabel("Two").onTap { log.append("tap") }.onChange { log.append(newValue) }
    .onAccessibilityPress { log.append("press") }"#;
    let mut page = Page::open(source, SIZE);
    let said = said(&page, "Two");
    act(&mut page, &said, Act::Press);
    assert_eq!(log(&page), ["true", "press"]);
}

#[test]
fn tab_enters_at_a_control_whose_page_says_that_it_is_on() {
    let radio = |value: bool| format!("RadioButton(value: {value}).onChange {{}}");
    let toggle = |value: bool| format!("Toggle(value: {value}).onChange {{}}.accessibilityRole(\"radioButton\")");
    let row = |value: bool| format!("HStack {{ RadioButton(value: {value}) }}.onTap {{}}");
    for (view, more, is_on) in [
        (radio(true), "", true),
        (radio(false), ".accessibilitySelected(true)", true),
        (radio(false), ".accessibilityValue(\"Large\")", false),
        (toggle(true), "", false),
        (toggle(false), ".accessibilitySelected(true)", true),
        (row(false), ".accessibilitySelected(true)", true),
        (row(false), ".accessibilityValue(true)", true),
        (row(true), ".accessibilityValue(false)", false),
    ] {
        let mut page = Page::open(
            &format!("VStack {{ RadioButton(value: false).onChange {{}}.id(\"a\")\n{view}{more}.id(\"b\") }}"),
            SIZE,
        );
        let b = page.id("b");
        let said = page.view.spoken().unwrap().entries().iter().find(|s| s.id == b).unwrap().flags & SELECTED != 0;
        let enters = page.key("tab") == Taken::Used && page.focus() == "b";
        assert_eq!((said, enters), (is_on, is_on), "{view}{more}");
    }
}

#[test]
fn a_text_with_a_name_of_its_own_says_its_words_as_the_value() {
    says(r#"Text("Left").accessibility("Battery", role: "staticTextValue")"#, r#"AXStaticText "Battery" value "Left""#);
}

#[test]
fn a_group_with_children_says_its_name_and_what_is_in_it() {
    says(
        r#"HStack { Text("Ann"); Text("3 new") }.accessibility("Chat", role: "groupWithChildren")"#,
        "AXGroup \"Chat\"\n  AXStaticText \"Ann\" value \"Ann\"\n  AXStaticText \"3 new\" value \"3 new\"",
    );
}

#[test]
fn a_role_that_does_not_exist_is_refused() {
    let compiled = |role: &str| {
        let source = format!("Text(\"a\").accessibility(\"b\", role: \"{role}\")");
        let libraries = Libraries::standard();
        let options = Options {
            prelude: None,
            libraries: &libraries,
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        compile(&source, &options).map(|_| ()).map_err(|e| e.message)
    };
    for role in ["button", "switch", "heading", "none", "tabGroup", "staticTextValue", "sensitive"] {
        assert_eq!(compiled(role), Ok(()));
    }
    assert!(compiled("buton").unwrap_err().starts_with("unknown role \"buton\"; use button, "));
}

const FIELDS: &str = r#"
import ui
state log = []
state code = ""
VStack {
    TextField("Code", text: $code).id("code")
    HStack { TextField("Other", text: $code) }.id("row")
    Text("Not a field").id("text")
}
on key(name) { log.append("key " + name) }
on keyUp(name) { log.append("up " + name) }
on fieldKey(name, id, send, mods) {
    log.append([name, id, send, mods])
    if name == "tab" { ui.pass() }
}
"#;

#[test]
fn a_field_s_keys_go_to_field_key_and_the_rest_to_the_field() {
    let mut page = Page::open(FIELDS, (400.0, 600.0));
    let code = page.id("code");
    let mut key = |name| page.press_with(name, code, true, false);
    let used = ["return", "up", "down", "escape", "pageUp", "pageDown", "ctrl+l", "cmd+1", "ctrl+option+5"];
    assert!(used.into_iter().all(&mut key));
    assert!(key("tab") && !key("shift+tab"), "from the first stop it leaves the page");
    let unused = ["space", "left", "right", "home", "end", "delete", "forwardDelete", "menu"];
    assert!(!unused.into_iter().chain(["a", "7", "shift+a", "option+a"]).any(&mut key));
    let log = page.get("log");
    assert!(log.starts_with(r#"[["return" "code" false []] ["up" "code" false []]"#), "{log}");
    let end = r#"["l" "code" false ["ctrl"]] ["1" "code" false ["cmd"]] ["5" "code" false ["option" "ctrl"]] ["tab" "code" false []] ["tab" "code" false ["shift"]]]"#;
    assert!(log.ends_with(end), "{log}");
    assert!(page.took().is_empty(), "ui.pass isn't the app's");
}

#[test]
fn the_return_that_sends_says_so_in_field_key() {
    let mut page = Page::open(FIELDS, (400.0, 600.0));
    let code = page.id("code");
    let mut press =
        |sends| page.view.key(&Key { name: "return", modifiers: 0, field: code, down: true, repeats: false, sends });
    assert_eq!(press(true).unwrap(), Taken::Used);
    assert_eq!(press(false).unwrap(), Taken::Used);
    assert_eq!(page.get("log"), r#"[["return" "code" true []] ["return" "code" false []]]"#);
}

#[test]
fn a_field_without_an_id_takes_the_one_around_it() {
    let mut page = Page::open(FIELDS, (400.0, 600.0));
    let drawing = page.view.drawing().unwrap();
    let fields: Vec<u64> = drawing
        .entries()
        .iter()
        .filter(|e| matches!(drawing.look(e).content, Content::Field(_)))
        .map(|e| e.id)
        .collect();
    assert!(page.press_with("down", fields[1], true, false));
    assert_eq!(page.get("log"), r#"[["down" "row" false []]]"#);
    let text = page.id("text");
    assert!(!page.press_with("down", text, true, false), "not a field");
    assert!(!page.press_with("down", u64::MAX, true, false), "gone");
    assert_eq!(page.get("log"), r#"[["down" "row" false []]]"#);
}

#[test]
fn signs_and_function_keys_have_names_when_they_go_up_too() {
    let mut page = Page::open(FIELDS, (400.0, 600.0));
    for key in ["f1", "f12", "insert", "ctrl++", "ctrl+?", "cmd+\u{e9}"] {
        assert!(page.press(key), "{key}");
    }
    assert!(page.release("+") && !page.release("+"));
    assert!(!page.press(".") && !page.press("shift+?"), "typed, so the app's");
    let code = page.id("code");
    assert!(page.press_with("ctrl+-", code, true, false) && !page.press_with("f1", code, true, false));
    let log = "\"key f1\" \"key f12\" \"key insert\" \"key +\" \"key ?\" \"key \\u{e9}\" \"up +\"";
    assert_eq!(page.get("log"), format!("[{log} [\"-\" \"code\" false [\"ctrl\"]]]"));
    for name in ["", "f0", "f13", "ab", "A", "\u{416}", "\n", " "] {
        let key = Key { name, modifiers: 0, field: 0, down: true, repeats: false, sends: false };
        assert!(page.view.key(&key).is_err(), "{name:?}");
    }
}

#[test]
fn a_key_let_go_is_told_once_to_the_page_that_heard_it_pressed() {
    let mut page = Page::open(FIELDS, (400.0, 600.0));
    assert!(!page.release("down"));
    assert!(page.press("ctrl+k"));
    assert!(page.release("k"), "Control went up first");
    assert!(!page.release("k"));
    assert!(!page.press("k"));
    assert!(!page.release("k"));
    let code = page.id("code");
    page.press_with("escape", code, true, false);
    assert!(!page.release("escape"), "the field had it");
    assert!(page.press("escape"));
    assert!(page.press_with("escape", code, false, false), "the page heard it pressed");
    assert_eq!(page.get("log"), r#"["key k" "up k" ["escape" "code" false []] "key escape" "up escape"]"#);
}

#[test]
fn passing_lasts_for_one_key() {
    let source = r#"
import ui
state n = 0
Text("\(n)")
on late() { ui.pass() }
on key(name) {
    n += 1
    if name == "down" { ui.pass(); n += 10 }
    if name == "up" { emit("late") }
}
"#;
    let mut page = Page::open(source, (100.0, 100.0));
    assert!(!page.press("down"));
    assert_eq!(page.get("n"), "11", "the handler goes on after ui.pass");
    assert!(page.press("left"));
    assert!(!page.press("up"), "a handler it emits to can pass");
    page.view.send("late", &[]);
    assert!(page.press("left"));
}

#[test]
fn rows_say_where_they_can_go_after_one_was_held() {
    for rule in ["moveDisabled(lifted)", "sticky(lifted)", "section(lifted)", "disabled(lifted)"] {
        let row = format!("Text(\"row \\(r)\").frame(width: 300, height: 40).id(\"r\\(r)\").{rule}");
        let mut page = Page::open(
            &format!(
                "state rows = [1, 2, 3, 4, 5]\nstate log = []\nScrollView {{ List(spacing: 0) {{ for r in rows key r {{ {row} }}.onMove {{ rows.move(from: from, to: to) }} }} }}"
            ),
            SIZE,
        );
        let says = |page: &Page| ["r1", "r2", "r3"].map(|row| actions(page, row));
        let before = says(&page);
        for drops in [true, false] {
            let press = Pointer { action: DOWN, clicks: 1, x: 20.0, y: 60.0, time: page.now, ..Pointer::default() };
            page.view.pointer(&press);
            page.view.pointer(&Pointer { action: MOVE, y: 70.0, ..press });
            page.update();
            assert!(page.view.items().dragged().is_some());
            set(&mut page, "log", "[1]");
            assert_ne!(says(&page), before, "{rule}");
            if drops {
                page.view.pointer(&Pointer { action: UP, y: 61.0, ..press });
                page.update();
            } else {
                page.key("escape");
            }
            assert_eq!(says(&page), before, "{rule}");
        }
    }
}

#[test]
fn a_page_hears_of_a_link_opened_by_a_key_or_a_click() {
    let source = r#"state log = []
VStack {
    Text { Span("one").link("https://a.b") }.id("one")
    Text { Span("two").link("https://c.d") }.id("two")
}
on link(url) { log.append(url) }"#;
    let mut page = Page::open(source, SIZE).find_links();
    page.key("tab");
    page.key("return");
    assert_eq!(log(&page), ["https://a.b"]);
    click(&mut page, "two");
    assert_eq!(log(&page), ["https://a.b", "https://c.d"]);
}

#[test]
fn a_section_starts_a_new_count_and_is_said_as_a_heading() {
    says(
        r#"List { for i in range(6) { Text("\(i)").section(i == 1 || i == 4) } }"#,
        r#"
        AXList
          AXRow "0" 1 of 1
          AXHeading "1"
          AXRow "2" 1 of 2
          AXRow "3" 2 of 2
          AXHeading "4"
          AXRow "5" 1 of 1
        "#,
    );
}

#[test]
fn a_list_starts_at_the_row_whose_value_says_that_it_is_chosen() {
    let source = r#"VStack {
    Button("B") {}.id("b")
    ScrollView {
        List {
            for i in range(9) key i {
                Text("L\(i)").frame(width: 50, height: 40).onTap {}.accessibility("T", role: "radioButton", value: i == 4).id("r\(i)")
            }
        }
    }.frame(height: 200)
}"#;
    let mut page = Page::open(source, SIZE);
    page.key("tab");
    page.key("tab");
    assert_eq!(page.focus(), "r4");
}

#[test]
fn a_view_that_is_not_focusable_still_takes_the_keyboard_on_a_press() {
    let source = r#"
state skips = true
state log = []
VStack(spacing: 0) {
    Button("One") {}.id("one")
    Button("Two") { log.append("two") }.focusable(!skips).id("two")
}
"#;
    let mut page = Page::open(source, SIZE);
    assert_eq!(around(&mut page), ["one"]);
    let flags = click(&mut page, "two");
    page.give_keyboard(flags);
    page.key("space");
    assert_eq!(page.get("log"), r#"["two" "two"]"#);
    for skips in ["false", "null"] {
        set(&mut page, "skips", skips);
        assert_eq!(around(&mut page), ["one", "two"], "{skips}");
    }
}

#[test]
fn a_view_of_the_app_s_is_a_stop_when_it_is_focusable() {
    let source = |says: &str| {
        format!(
            r#"state open = true
VStack {{ Button("One") {{}}.id("one"); Media("a"){says}.frame(width: 40, height: 40).id("own") }}"#
        )
    };
    for (says, stops, takes_press) in [
        ("", false, false),
        (".focusable(true)", true, true),
        (".takesFocus(true)", true, true),
        (".takesFocus(true).focusable(false)", false, true),
    ] {
        let mut page = Page::open(&source(says), SIZE);
        assert_eq!(around(&mut page).contains(&"own".to_owned()), stops, "{says}");
        assert_eq!(click(&mut page, "own") & FOCUSES == 0, takes_press, "{says}");
    }
    for (says, keeps) in [(".focusable(open)", false), (".takesFocus(true).focusable(open)", true)] {
        let mut page = Page::open(&source(says), SIZE);
        page.key("tab");
        page.key("tab");
        assert_eq!(page.focus(), "own", "{says}");
        set(&mut page, "open", "false");
        assert_eq!(page.focus() == "own", keeps, "{says}");
        assert_eq!(click(&mut page, "own") & FOCUSES == 0, keeps, "{says}");
    }
}

#[test]
fn a_row_of_several_views_is_a_stop_when_tab_passes_one_at_its_top() {
    for button in ["", "Button(\"y\") {}.focusable(false) "] {
        let row = format!("{button}Text(\"t\").id(\"r\\(r)\") Button(\"x\") {{}}.focusable(off).id(\"x\\(r)\")");
        let source = format!(
            "state rows = [1, 2, 3]\nstate off = false\nVStack {{ for r in rows key r {{ {row} }}.onMove {{ rows.move(from: from, to: to) }} }}"
        );
        let mut page = Page::open(&source, SIZE);
        assert_eq!(around(&mut page), ["r1", "r2", "r3"], "{button}");
        page.view.focus(To::First);
        page.key("option+shift+down");
        assert_eq!(page.get("rows"), "[2 1 3]", "{button}");
        set(&mut page, "off", "true");
        assert_eq!(around(&mut page), ["x2", "x1", "x3"], "{button}");
    }
}
