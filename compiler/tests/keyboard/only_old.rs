use loom_page::keys::Taken;
use loom_page::pointer::{DOWN, FOCUSES, UP};
use loom_page::view::{Act, To, WHOLE};

use crate::act::{act, log, said};
use crate::focus::around;
use crate::page::Page;
use crate::pressed::{click, middle, touch};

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
fn a_button_can_leave_the_keyboard_with_a_field() {
    let source = r#"
state name = ""
VStack {
    TextField("Name", text: $name).id("name")
    Button("Bold") {}.takesFocus(false).id("bold")
}
"#;
    let mut page = Page::open(source, SIZE);
    let name = page.id("name");
    page.view.focus(To::Item(name, WHOLE));
    page.keyboard = name;
    page.update();
    assert_eq!(click(&mut page, "bold") & FOCUSES, 0);
    assert_eq!((page.focus().as_str(), page.keyboard), ("name", name));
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
