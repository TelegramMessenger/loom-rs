use std::rc::Rc;

use loom_page::drawing::Content;
use loom_page::keys::{Key, Taken};
use loom_page::layout::Motion;
use loom_page::view::{Event, To, WHOLE};
use loom_page::{LongList, Value};

use crate::page::Page;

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
fn signs_and_function_keys_have_names() {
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
fn a_key_with_no_name_of_loom_s_is_refused() {
    let mut page = Page::open(FIELDS, (400.0, 600.0));
    for name in ["", "backspace", "A", "É", "Return", "F1", "ab", "\t"] {
        assert!(
            page.view.key(&Key { name, modifiers: 0, field: 0, down: true, repeats: false, sends: false }).is_err(),
            "{name}"
        );
    }
    assert_eq!(page.get("log"), "[]");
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

fn scroll_page(content: &str) -> String {
    format!("import ui\nstate rows = []\n{content}\non key(name) {{ ui.pass() }}\n")
}

#[test]
fn keys_scroll_the_first_list_that_can() {
    let source = scroll_page(
        r#"VStack(spacing: 0) {
    ScrollView(.horizontal) { HStack(spacing: 0) { for i in range(20) { Rect().frame(width: 60, height: 40) } } }.frame(height: 40).id("strip")
    ScrollView { Rect().frame(width: 40, height: 10) }.frame(height: 100).id("short")
    ScrollView { VStack(spacing: 0) { for i in range(20) { Rect().frame(width: 40, height: 60) } } }.frame(height: 200).id("long")
}"#,
    );
    let mut page = Page::open(&source, (300.0, 400.0));
    assert!(page.press("pageDown"));
    assert_eq!(page.took(), ["scroll #long 176"]);
    assert!(page.press("shift+space"));
    assert_eq!(page.took(), ["scroll #long 0"]);
    assert!(page.press("home") && page.press("pageUp"), "at the top already, and still the list's");
    assert!(page.took().is_empty());
    assert!(!page.press("up") && !page.press("return") && !page.press("tab"));
    assert!(page.press("end"));
    assert_eq!(page.took(), ["scroll #long 1000"]);

    let short = scroll_page(r#"ScrollView { Rect().frame(width: 40, height: 10) }.id("short")"#);
    assert!(!Page::open(&short, (300.0, 400.0)).press("pageDown"));
}

#[test]
fn up_and_down_scroll_what_is_around_the_focus_and_then_what_is_around_that() {
    let source = scroll_page(
        r#"ScrollView { VStack(spacing: 0) {
    ScrollView { VStack(spacing: 0) {
        Button("In") {}.frame(height: 40).id("in")
        Rect().frame(width: 40, height: 220)
    } }.frame(height: 200).id("inner")
    Rect().frame(width: 40, height: 400)
    ScrollView { Rect().frame(width: 40, height: 900) }.frame(height: 200).id("other")
} }.id("outer")"#,
    );
    let mut page = Page::open(&source, (300.0, 400.0));
    assert!(!page.press("up"), "at the top it is the app's");
    assert!(page.press("down"));
    assert_eq!(page.took(), ["scroll #outer 60"], "0.15 of what shows, and nothing has the focus");
    assert!(page.press("up"));
    assert_eq!(page.took(), ["scroll #outer 0"]);
    page.press("tab");
    page.took();
    assert!(page.press("down"));
    assert_eq!(page.took(), ["scroll #inner 30"]);
    assert!(page.press("down"));
    assert_eq!(page.took(), ["scroll #inner 60"], "its end");
    assert!(page.press("down"));
    assert_eq!(page.took(), ["scroll #outer 60"]);
    let outer = page.id("outer");
    page.view.scrolled(outer, 400.0, 400.0);
    page.update();
    assert!(!page.press("down"), "no other list takes it");
    for key in ["shift+down", "ctrl+down", "option+down", "cmd+up", "option+shift+up"] {
        assert!(!page.press(key), "{key}");
    }
    assert!(page.took().is_empty());
}

#[test]
fn down_leaves_another_list_alone_unless_the_focus_is_in_none_that_scrolls() {
    let source = scroll_page(
        r#"VStack(spacing: 0) {
    ScrollView { Rect().frame(width: 40, height: 900) }.frame(height: 100).id("first")
    ScrollView { VStack(spacing: 0) {
        Button("In") {}.frame(height: 40).id("in")
        Rect().frame(width: 40, height: 65)
    } }.frame(height: 100).id("second")
    ScrollView { Button("Short") {}.frame(height: 40).id("short") }.frame(height: 100)
}"#,
    );
    let mut page = Page::open(&source, (300.0, 400.0));
    let at = page.id("in");
    page.view.focus(To::Item(at, WHOLE));
    page.update();
    assert!(page.press("down"), "5 points are left");
    assert_eq!(page.took(), ["scroll #second 5"]);
    assert!(!page.press("down"));
    assert!(page.took().is_empty());
    let at = page.id("short");
    page.view.focus(To::Item(at, WHOLE));
    page.update();
    assert!(page.press("down"));
    assert_eq!(page.took(), ["scroll #first 15"]);
}

#[test]
fn a_key_turns_back_a_scroll_that_has_only_begun() {
    let source = scroll_page(r#"ScrollView { Rect().frame(width: 40, height: 1200) }.id("page")"#);
    let mut page = Page::open(&source, (300.0, 400.0));
    let scroll = page.id("page");
    for (from, to, there, back) in [(0.0, 60.0, "down", "up"), (800.0, 740.0, "up", "down")] {
        page.view.scrolled(scroll, from, from);
        page.update();
        assert!(!page.press(back), "it is at that end");
        assert_eq!(page.send(there, 0, true, false), Taken::Used);
        page.step();
        while page.view.next_event().is_some() {}
        page.view.scrolled(scroll, from, to);
        page.step();
        assert_eq!(page.send(back, 0, true, false), Taken::Used, "{back}");
        page.update();
        assert_eq!(page.took(), [format!("scroll #page {from}")]);
    }
}

#[test]
fn what_uses_the_arrows_keeps_up_and_down() {
    let source = r#"
import ui
state level = 0.5
state tab = 0
state color = 1
state takes = false
state heard = []
ScrollView { VStack(spacing: 0) {
    Slider(value: $level).frame(width: 200, height: 20).id("slider")
    Segments(titles: ["One", "Two"], binding: $tab).frame(width: 200, height: 30).id("segments")
    ComboBox(titles: ["Red", "Green", "Blue"], binding: $color).frame(width: 200, height: 30).id("combo")
    List(spacing: 0) { for r in range(3) key r { Button("Row \(r)") {}.frame(height: 40).id("r\(r)") } }
    Button("Last") {}.frame(height: 40).id("last")
    Rect().frame(width: 40, height: 2000)
} }.id("page")
on key(name) { heard.append(name); if !takes { ui.pass() } }
"#;
    let mut page = Page::open(source, (300.0, 400.0));
    let scroll = page.id("page");
    page.view.scrolled(scroll, 5.0, 5.0);
    page.update();
    for (id, uses) in [("slider", true), ("segments", false)] {
        let at = page.id(id);
        page.view.focus(To::Item(at, WHOLE));
        page.update();
        page.took();
        assert_eq!((page.press("down"), page.press("up")), (uses, uses), "{id}");
        page.update();
        assert!(page.took().is_empty(), "{id}");
    }
    let combo = page.id("combo");
    page.view.focus(To::Item(combo, WHOLE));
    assert!(page.press("down"));
    assert_eq!(page.get("color"), "2");
    let row = page.id("r2");
    page.view.focus(To::Item(row, WHOLE));
    page.update();
    page.took();
    assert!(page.press("down"), "the list's, at its end too");
    assert!(page.took().is_empty());
    let last = page.id("last");
    page.view.focus(To::Item(last, WHOLE));
    let takes = page.view.slot("takes").unwrap();
    page.view.set(takes, Value::Bool(true));
    page.update();
    page.took();
    assert!(page.press("down"));
    assert!(page.took().is_empty(), "the page's handler took it");
    page.view.set(takes, Value::Bool(false));
    page.view.scrolled(scroll, 5.0, 5.0);
    page.update();
    page.took();
    assert!(page.press("down"));
    assert_eq!(page.took(), ["scroll #page 65"]);
}

#[test]
fn a_held_arrow_adds_up() {
    let source = scroll_page(
        r#"ScrollView { Rect().frame(width: 40, height: 1200) }.contentInsets(top: 50, bottom: 50).id("long")"#,
    );
    let mut page = Page::open(&source, (300.0, 300.0));
    let mut went = Vec::new();
    for repeats in [false, true, true] {
        page.view
            .key(&Key { name: "down", modifiers: 0, field: 0, down: true, repeats, sends: false })
            .map(|taken| assert_eq!(taken, Taken::Used))
            .unwrap();
        page.step();
        while let Some(event) = page.view.next_event() {
            if let Event::Scroll { to, motion, .. } = event {
                went.push((to, motion));
            }
        }
    }
    assert_eq!(went, [30.0, 60.0, 90.0].map(|to| (to, Motion::Line)), "it glides on, also while the key repeats");
}

#[test]
fn keys_before_an_update_add_up() {
    let source = scroll_page(
        r#"ScrollView { VStack(spacing: 0) { for i in range(20) { Rect().frame(width: 40, height: 60) } } }.id("long")"#,
    );
    let mut page = Page::open(&source, (300.0, 224.0));
    for _ in 0..3 {
        assert!(page.press_with("pageDown", 0, true, true));
    }
    assert!(page.view.needs_update());
    page.update();
    assert_eq!(page.took(), ["scroll #long 600"]);
}

#[test]
fn a_page_is_what_shows_between_the_insets() {
    let source = scroll_page(
        r#"ScrollView { VStack(spacing: 0) { for i in range(20) { Rect().frame(width: 40, height: 60) } } }.contentInsets(top: 50, bottom: 26).id("long")"#,
    );
    let mut page = Page::open(&source, (300.0, 300.0));
    assert!(page.press("pageDown"));
    assert_eq!(page.took(), ["scroll #long 200"]);
}

#[test]
fn keys_reach_both_ends_of_a_long_list() {
    let source = scroll_page(
        r#"ScrollView { List { for row in rows key row { Text("row \(row)").frame(height: 40) } } }.id("long")"#,
    );
    let mut page = Page::open(&source, (300.0, 400.0));
    let slot = page.view.slot("rows").unwrap();
    page.view.set(slot, Value::LongList(Rc::new(LongList { id: 1, len: 1000, version: 0 })));
    page.update();
    let shows = |page: &Page, row: usize| {
        let drawing = page.view.drawing().unwrap();
        let text = format!("row {row}");
        drawing.entries().iter().any(
            |e| matches!(&drawing.look(e).content, Content::Text(t) if t.runs.first().is_some_and(|r| *r.text == *text)),
        )
    };
    assert!(shows(&page, 0) && !shows(&page, 999));
    assert!(page.press("end"));
    assert!(shows(&page, 999) && !shows(&page, 0));
    assert!(page.press("home"));
    assert!(shows(&page, 0) && !shows(&page, 999));
}
