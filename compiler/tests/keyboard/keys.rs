use std::rc::Rc;

use loom_page::drawing::Content;
use loom_page::keys::{Key, Taken};
use loom_page::layout::Motion;
use loom_page::pointer::{CONTROL, SHIFT};
use loom_page::view::{Event, To, WHOLE};
use loom_page::{LongList, Value, json};

use crate::page::{Page, root};

const FIELDS: &str = r#"component Page {
    state log: [string] = []
    state code = ""

    VStack(spacing: 8, alignment: .center) {
        TextField($code, placeholder: "Code")
            .id("code")
            .onKey("Up") { log.append("up") }
            .onKey("Down") { log.append("down") }
            .onKey("Escape") { log.append("escape") }
            .onKey("PageUp") { log.append("pageUp") }
            .onKey("PageDown") { log.append("pageDown") }
            .onKey("Ctrl+L") { log.append("ctrl+l") }
            .onKey("Cmd+1") { log.append("cmd+1") }
            .onKey("Ctrl+Alt+5") { log.append("ctrl+option+5") }
            .onKey("Ctrl+-") { log.append("ctrl+-") }
        HStack(spacing: 8) { TextField($code, placeholder: "Other").id("other") }.id("row")
        Text("Not a field").id("text")
    }
    .justify(.center)
    .onKey("F1") { log.append("key f1") }
    .onKey("F12") { log.append("key f12") }
    .onKey("Insert") { log.append("key insert") }
    .onKey("Ctrl++") { log.append("key +") }
    .onKey("Ctrl+?") { log.append("key ?") }
    .onKey("Cmd+É") { log.append("key é") }
}"#;

#[test]
fn a_field_s_keys_go_to_its_handlers_and_the_rest_to_the_field() {
    let mut page = Page::open(FIELDS, (400.0, 600.0));
    let code = page.id("code");
    let mut key = |name| page.press_with(name, code, true, false);
    let used = ["up", "down", "escape", "pageUp", "pageDown", "ctrl+l", "cmd+1", "ctrl+option+5"];
    assert!(used.into_iter().all(&mut key));
    assert!(key("tab") && !key("shift+tab"), "from the first stop it leaves the page");
    let unused = ["return", "space", "left", "right", "home", "end", "delete", "forwardDelete", "menu"];
    assert!(!unused.into_iter().chain(["a", "7", "shift+a", "option+a"]).any(&mut key));
    assert!(!["shift+up", "option+up", "ctrl+m", "ctrl+1"].into_iter().any(&mut key), "no handler names them");
    let log = r#"["up" "down" "escape" "pageUp" "pageDown" "ctrl+l" "cmd+1" "ctrl+option+5"]"#;
    assert_eq!(page.get("log"), log);
    let others = ["other", "row", "text"].map(|name| page.id(name));
    for other in others.into_iter().chain([u64::MAX]) {
        assert!(!page.press_with("down", other, true, false), "no field with a handler");
    }
    assert_eq!(page.get("log"), log);
    assert!(page.took().is_empty());
}

#[test]
fn a_return_in_a_field_is_left_to_the_app_which_says_when_it_sends() {
    let source = r#"component Page {
    state log: [string] = []
    state draft = ""

    VStack {
        TextField($draft, placeholder: "Message")
            .lineLimit(5)
            .id("draft")
            .onSubmit {
                log.append(draft)
                draft = ""
            }
    }
    .onKey("Escape") { log.append("escape") }
}"#;
    let mut page = Page::open(source, (400.0, 600.0));
    let field = page.id("draft");
    let mut press = |modifiers, repeats, sends| {
        let key = Key { name: "return", modifiers, field, down: true, repeats, sends };
        page.view.key(&key).unwrap()
    };
    assert_eq!(press(0, false, true), Taken::Unused, "one that sends");
    assert_eq!(press(0, true, true), Taken::Unused, "held down");
    assert_eq!(press(SHIFT, false, false), Taken::Unused, "one with Shift");
    page.update();
    assert_eq!(page.get("log"), "[]", "no key runs anything by itself");
    page.view.changed(field, Value::string("two\nlines"), false).unwrap();
    page.update();
    assert_eq!((page.get("log"), page.get("draft")), ("[]".into(), r#""two\u{a}lines""#.into()), "Shift adds a line");
    page.view.changed(field, Value::string("two\nlines"), true).unwrap();
    page.update();
    assert_eq!((page.get("log"), page.get("draft")), (r#"["two\u{a}lines"]"#.into(), r#""""#.into()));
    assert!(page.press_with("escape", field, true, false), "the page hears the field's other keys");
}

#[test]
fn a_return_in_a_field_sends_or_adds_a_line_though_the_page_names_the_key() {
    let source = r#"component Page {
    state log: [string] = []
    state draft = "Hi"

    VStack {
        TextField($draft, placeholder: "Message").lineLimit(5).id("draft").onSubmit { log.append("sent") }
    }
    .onKey("Enter") { log.append("key") }
    .onKey("Shift+Enter") { log.append("shifted") }
}"#;
    let mut page = Page::open(source, (400.0, 600.0));
    let field = page.id("draft");
    for (modifiers, repeats) in [(0, false), (0, true), (SHIFT, false)] {
        let sends = modifiers == 0;
        let key = Key { name: "return", modifiers, field, down: true, repeats, sends };
        let is_the_app_s = page.view.key(&key).unwrap() == Taken::Unused;
        if is_the_app_s && !repeats {
            let text = if sends { "Hi" } else { "Hi, you" };
            page.view.changed(field, Value::string(text), sends).unwrap();
        }
        page.update();
    }
    let wanted = (r#"["sent"]"#.into(), r#""Hi, you""#.into());
    assert_eq!((page.get("log"), page.get("draft")), wanted, "the field comes first");
}

#[test]
fn a_page_hears_the_returns_that_a_field_does_nothing_with() {
    let source = r#"component Page {
    state log: [string] = []
    state name = ""
    state draft = ""

    VStack {
        TextField($name).id("plain")
        TextField($name).id("sends").onSubmit { log.append("sent") }
        TextField($draft).lineLimit(5).id("tall")
        TextField($draft).lineLimit(5).id("tall and sends").onSubmit { log.append("sent") }
    }
    .onKey("Enter") { log.append("key") }
    .onKey("Shift+Enter") { log.append("shifted") }
    .onKey("Mod+Enter") { log.append("with Mod") }
}"#;
    let mut page = Page::open(source, (400.0, 600.0));
    let (all, with_mod) = (r#"["key" "shifted" "with Mod"]"#, r#"["with Mod"]"#);
    for (field, says_when_it_sends, wanted) in [
        ("plain", true, all),
        ("plain", false, all),
        ("sends", true, with_mod),
        ("sends", false, with_mod),
        ("tall", true, r#"["key" "with Mod"]"#),
        ("tall", false, with_mod),
        ("tall and sends", true, with_mod),
        ("tall and sends", false, with_mod),
    ] {
        let id = page.id(field);
        for modifiers in [0, SHIFT, CONTROL] {
            let sends = says_when_it_sends && (!field.starts_with("tall") || modifiers != SHIFT);
            page.view.key(&Key { name: "return", modifiers, field: id, down: true, repeats: false, sends }).unwrap();
            page.update();
        }
        assert_eq!(page.get("log"), wanted, "{field}, {says_when_it_sends}");
        let log = page.view.slot("log").unwrap();
        page.view.set(log, Value::list(Vec::new()));
    }
}

#[test]
fn signs_and_function_keys_have_names() {
    let mut page = Page::open(FIELDS, (400.0, 600.0));
    for key in ["f1", "f12", "insert", "ctrl++", "ctrl+?", "cmd+\u{e9}"] {
        assert!(page.press(key), "{key}");
    }
    assert!(!page.release("+"), "no handler hears a key go up");
    assert!(!page.press(".") && !page.press("shift+?"), "typed, so the app's");
    let code = page.id("code");
    assert!(page.press_with("ctrl+-", code, true, false) && !page.press_with("f1", code, true, false));
    let log = r#"["key f1" "key f12" "key insert" "key +" "key ?" "key \u{e9}" "ctrl+-"]"#;
    assert_eq!(page.get("log"), log);
    for name in ["", "f0", "f13", "ab", "A", "\u{416}", "\n", " "] {
        let key = Key { name, modifiers: 0, field: 0, down: true, repeats: false, sends: false };
        assert!(page.view.key(&key).is_err(), "{name:?}");
    }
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

fn scroll_page(content: &str) -> String {
    format!("component Page(rows: [int] = []) {{\n{content}.onKey(\"Insert\") {{ }}\n}}")
}

#[test]
fn keys_scroll_the_first_list_that_can() {
    let source = scroll_page(
        r#"    VStack(alignment: .center) {
        ScrollView(.horizontal) {
            HStack { for i in range(20) { Rectangle().frame(width: 60, height: 40) } }
        }.frame(height: 40).id("strip")
        ScrollView { Rectangle().frame(width: 40, height: 10) }.frame(height: 100).id("short")
        ScrollView {
            VStack { for i in range(20) { Rectangle().frame(width: 40, height: 60) } }
        }.frame(height: 200).id("long")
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

    let short = scroll_page(r#"ScrollView { Rectangle().frame(width: 40, height: 10) }.id("short")"#);
    assert!(!Page::open(&short, (300.0, 400.0)).press("pageDown"));
}

#[test]
fn up_and_down_scroll_what_is_around_the_focus_and_then_what_is_around_that() {
    let source = scroll_page(
        r#"    ScrollView {
        VStack(alignment: .center) {
            ScrollView {
                VStack(alignment: .center) {
                    Button("In").onTap { }.frame(height: 40).id("in")
                    Rectangle().frame(width: 40, height: 220)
                }
            }.frame(height: 200).id("inner")
            Rectangle().frame(width: 40, height: 400)
            ScrollView { Rectangle().frame(width: 40, height: 900) }.frame(height: 200).id("other")
        }
    }.id("outer")"#,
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
        r#"    VStack(alignment: .center) {
        ScrollView { Rectangle().frame(width: 40, height: 900) }.frame(height: 100).id("first")
        ScrollView {
            VStack(alignment: .center) {
                Button("In").onTap { }.frame(height: 40).id("in")
                Rectangle().frame(width: 40, height: 65)
            }
        }.frame(height: 100).id("second")
        ScrollView { Button("Short").onTap { }.frame(height: 40).id("short") }.frame(height: 100)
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
    let source = scroll_page(r#"ScrollView { Rectangle().frame(width: 40, height: 1200) }.id("page")"#);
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
    let source = r#"component Page(takes: bool = false) {
    state level = 0.5
    state tab = 0
    state color = 1

    ScrollView {
        VStack(alignment: .center) {
            Slider($level).frame(width: 200, height: 20).id("slider")
            Segments($tab) {
                Option(0) { Text("One") }
                Option(1) { Text("Two") }
            }.frame(width: 200, height: 30).id("segments")
            ComboBox($color) {
                Option(0) { Text("Red") }
                Option(1) { Text("Green") }
                Option(2) { Text("Blue") }
            }.frame(width: 200, height: 30).id("combo")
            List {
                for r in range(3) {
                    Button("Row \(r)").onTap { }.frame(height: 40).id("r\(r)")
                }
            }
            Button("Last").onTap { }.frame(height: 40).id("last")
            Rectangle().frame(width: 40, height: 2000)
        }
    }.id("page").onKey("Down", when: takes) { }
}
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
        r#"ScrollView { Rectangle().frame(width: 40, height: 1200) }.contentInsets(top: 50, bottom: 50).id("long")"#,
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
        r#"ScrollView { VStack { for i in range(20) { Rectangle().frame(width: 40, height: 60) } } }.id("long")"#,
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
        r#"ScrollView { VStack { for i in range(20) { Rectangle().frame(width: 40, height: 60) } } }.contentInsets(top: 50, bottom: 26).id("long")"#,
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

#[test]
fn the_viewer_of_the_media_page_turns_and_closes_by_key() {
    let source = std::fs::read_to_string(root().join("tests/compiler/pages/demos/recipes-media.recipe.loom")).unwrap();
    let mut page = Page::open(&source.replace("component RecipesMediaRecipe", "component Page"), (800.0, 600.0));
    let items = r#"[{"id": 1, "hue": 10}, {"id": 2, "hue": 20}, {"id": 3, "hue": 30}]"#;
    let slot = page.view.slot("viewing").unwrap();
    assert!(!page.press("right") && !page.press("escape"));
    page.view.set(page.view.slot("items").unwrap(), json::parse(items).unwrap());
    page.view.set(slot, Value::Int(2));
    page.update();
    let after = ["right", "left", "left", "escape"].map(|key| {
        assert!(page.press(key), "{key}");
        page.get("viewing")
    });
    assert_eq!(after, ["3", "2", "1", "0"]);
    assert!(!page.press("left"));
}
