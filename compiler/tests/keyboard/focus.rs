use std::fmt::Write;

use loom_page::drawing::{CHANGE_CONTENT, IS_DISABLED, IS_FOCUSED, TAB_PASSES, TAKES_FOCUS};
use loom_page::keys::{Key, Taken};
use loom_page::pointer::{DOWN, FOCUSES, Pointer, UP};
use loom_page::view::{To, WHOLE};
use loom_page::{Value, json};

use crate::page::Page;

const SIZE: (f64, f64) = (400.0, 600.0);

fn set(page: &mut Page, name: &str, value: &str) {
    let slot = page.view.slot(name).unwrap();
    page.view.set(slot, json::read(value.as_bytes(), 1 << 16, 8, false).unwrap());
    page.update();
}

fn click(page: &mut Page, id: &str) -> u32 {
    let now = page.now;
    let c = page.view.corners(page.id(id), now).unwrap();
    let (x, y) = ((c[0].0 + c[2].0) / 2.0, (c[0].1 + c[2].1) / 2.0);
    let mut event =
        |action| page.view.pointer(&Pointer { action, clicks: 1, x, y, time: now, ..Pointer::default() }).flags;
    let flags = event(DOWN);
    event(UP);
    page.update();
    flags
}

pub fn around(page: &mut Page) -> Vec<String> {
    let mut out = Vec::new();
    page.view.focus(To::Nothing);
    while page.key("tab") == Taken::Used {
        out.push(page.focus());
    }
    out
}

const FORM: &str = r#"component Page(shown: bool = true, off: bool = false) {
    state log: [string] = []
    state name = ""
    state on = false

    VStack(spacing: 8, alignment: .center) {
        Button("First").onTap { log.append("first") }.id("first")
        TextField($name, placeholder: "Name")
            .frame(width: 200, height: 22)
            .onFocus { e => log.append("\(e.focused)") }
            .id("name")
        Text {
            Span("Read the ")
            Span("terms").link("https://a.b")
            Span(" and ")
            Span("the").link("https://c.d")
            Span(" policy").link("https://c.d")
        }.id("text")
        Toggle($on).id("switch")
        if shown { Button("Third").onTap { log.append("third") }.disabled(off).id("third") }
        HStack(spacing: 8) {
            Button("Last").onTap { ui.focus("row") }.id("last")
            Button("Back").onTap { ui.unfocus() }.id("back")
        }.id("row")
    }.justify(.center).onLink { url => log.append(url) }
}
"#;

#[test]
fn a_page_works_from_end_to_end_with_the_keyboard() {
    let mut page = Page::open(FORM, SIZE);
    assert_eq!(around(&mut page), ["first", "name", "text:1", "text:3", "switch", "third", "last", "back"]);
    assert_eq!(page.get("log"), r#"["true" "false"]"#);
    set(&mut page, "log", "[]");
    page.moved.clear();

    assert_eq!(page.focus(), "");
    assert_ne!(page.view.focus(To::First), 0);
    page.update();
    assert_eq!(page.focus(), "first");
    assert_eq!(page.key("space"), Taken::Used);
    page.key("tab");
    assert_eq!(page.moved.pop().unwrap().0, "name", "the field gets the keyboard");
    page.key("tab");
    assert_eq!(page.moved.pop().unwrap().0, "text", "and gives it back to the page");
    page.key("return");
    page.key("tab");
    page.key("space");
    page.key("tab");
    page.key("space");
    assert_eq!(page.get("on"), "true");
    page.key("tab");
    page.key("return");
    assert_eq!(page.get("log"), r#"["first" "true" "false" "https://a.b" "https://c.d" "third"]"#);
    assert!(page.moved.is_empty());

    page.key("tab");
    page.key("tab");
    assert_eq!(page.focus(), "back");
    page.key("shift+tab");
    page.key("space");
    assert_eq!(page.focus(), "last", "the first thing in the row that takes it");
    assert_eq!(page.moved.pop().unwrap().0, "last");
    page.key("tab");
    page.key("space");
    assert_eq!((page.focus().as_str(), page.moved.pop().unwrap().0.as_str()), ("", ""));
}

#[test]
fn keys_typed_before_the_app_moves_the_keyboard_leave_it_where_they_end() {
    let source = r#"component Page {
    state name = ""

    VStack(spacing: 8, alignment: .center) {
        TextField($name, placeholder: "Name").id("name")
        Button("Next").onTap { }.id("next")
    }.justify(.center)
}"#;
    for (then, focus) in [("tab", "next"), ("escape", "")] {
        let mut page = Page::open(source, SIZE);
        for key in ["tab", then] {
            assert_eq!(page.send(key, 0, true, false), Taken::Used);
        }
        page.update();
        assert_eq!((page.focus().as_str(), page.keyboard, page.moved.len()), (focus, 0, 0));
    }
}

#[test]
fn a_page_can_focus_something_before_it_is_drawn() {
    let source = r#"component Page {
    state query = ""
    public func shown() { ui.focus("search") }

    VStack(spacing: 8, alignment: .center) {
        Button("Close").onTap { }.id("close")
        TextField($query, placeholder: "Search").id("search")
    }.justify(.center)
}"#;
    let mut page = Page::open_with(source, SIZE, |view| {
        assert!(view.send("shown", &[]));
        view.update(1.0);
    });
    assert_eq!(page.focus(), "search");
    let (name, args) = page.moved.pop().unwrap();
    assert_eq!((name.as_str(), args.len()), ("search", 0));
    assert!(page.moved.is_empty() && page.took().is_empty(), "ui.focus isn't the app's");
}

#[test]
fn the_page_says_when_it_has_nothing_to_focus() {
    let mut page = Page::open(
        r#"component Page {
    VStack(spacing: 8, alignment: .center) {
        Text("Nothing")
        Button("Off").onTap { }.disabled().id("off")
    }.justify(.center)
}"#,
        SIZE,
    );
    assert_eq!(page.view.focus(To::First), 0);
    assert_eq!(page.view.focus(To::Last), 0);
    let off = page.id("off");
    assert_eq!(page.view.focus(To::Item(off, WHOLE)), 0);
    assert_eq!(page.view.focus(To::Item(u64::MAX, WHOLE)), 0);
    assert_eq!((page.key("tab"), page.key("shift+tab")), (Taken::LeavesForward, Taken::LeavesBack));
    assert!(!page.view.needs_update());
}

#[test]
fn focus_moves_on_when_its_item_goes() {
    let mut page = Page::open(FORM, SIZE);
    let third = page.id("third");
    page.view.focus(To::Item(third, WHOLE));
    page.update();
    set(&mut page, "off", "true");
    assert_eq!(page.focus(), "third", "a disabled item keeps it");
    assert_eq!((page.key("space"), page.get("log").as_str()), (Taken::Used, "[]"));
    set(&mut page, "shown", "false");
    assert_eq!(page.focus(), "last");
    assert!(page.moved.is_empty());

    let source = r#"component Page(rows: [int] = [1, 2, 3]) {
    state name = ""

    VStack(spacing: 8, alignment: .center) {
        for r in rows {
            HStack(spacing: 8) {
                Text("\(r)")
                TextField($name, placeholder: "").frame(width: 50, height: 20).id("f\(r)")
            }
        }
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    let last = page.id("f3");
    assert_eq!(page.view.focus(To::Item(last, WHOLE)), last);
    page.update();
    assert!(page.moved.is_empty(), "the app gave it the keyboard itself");
    set(&mut page, "rows", "[0, 1, 2]");
    assert_eq!((page.focus().as_str(), page.moved.pop().unwrap().0.as_str()), ("f2", "f2"), "the one before");
    set(&mut page, "rows", "[2, 1, 0]");
    assert_eq!(page.focus(), "f2", "it only moved");
    set(&mut page, "rows", "[1, 0]");
    assert_eq!(page.focus(), "f1", "the next one");
    set(&mut page, "rows", "[]");
    assert_eq!((page.focus().as_str(), page.moved.pop().unwrap().0.as_str()), ("", ""), "the app has the keyboard");
}

#[test]
fn tab_goes_on_from_a_click() {
    let mut page = Page::open(FORM, SIZE);
    assert_eq!(click(&mut page, "third") & FOCUSES, FOCUSES);
    assert_eq!(page.focus(), "", "a click shows no focus");
    page.key("tab");
    assert_eq!(page.focus(), "last");
    click(&mut page, "third");
    assert_eq!(page.focus(), "last");
    page.key("shift+tab");
    assert_eq!(page.focus(), "switch");
    click(&mut page, "third");
    set(&mut page, "shown", "false");
    page.key("tab");
    assert_eq!(page.focus(), "last", "what was clicked is gone");
    assert_eq!(click(&mut page, "name") & FOCUSES, 0, "the app gives its field the keyboard");
}

#[test]
fn a_page_gets_tab_only_when_it_asks() {
    let open = |keys: &str| {
        let source = format!(
            r#"component Page {{
    state log: [string] = []

    VStack(spacing: 8, alignment: .center) {{
        Button("One").onTap {{ }}.id("one")
        Button("Two").onTap {{ }}.id("two")
    }}.justify(.center){keys}
}}"#
        );
        Page::open(&source, SIZE)
    };
    let mut page = open(r#".onKey("Escape") { log.append("escape") }"#);
    assert_eq!((page.key("tab"), page.focus().as_str(), page.get("log").as_str()), (Taken::Used, "one", "[]"));
    assert_eq!(page.key("ctrl+tab"), Taken::Unused, "the system's, or the app's");
    assert_eq!((page.key("escape"), page.get("log").as_str()), (Taken::Used, r#"["escape"]"#));

    let mut page = open(r#".onKey("Tab") { log.append("tab") }.onKey("Ctrl+Tab") { log.append("ctrl+tab") }"#);
    assert_eq!((page.key("tab"), page.focus().as_str()), (Taken::Used, ""));
    assert_eq!(page.get("log"), r#"["tab"]"#);
    assert_eq!((page.key("shift+tab"), page.focus().as_str()), (Taken::Used, "two"), "the page didn't ask for it");
    assert_eq!((page.key("ctrl+tab"), page.focus().as_str()), (Taken::Used, "two"));
    assert_eq!(page.key("space"), Taken::Used);
    assert_eq!(page.get("log"), r#"["tab" "ctrl+tab"]"#, "the button had Space");
}

#[test]
fn escape_clears_focus_when_the_page_passes_it() {
    let source = r#"component Page {
    state open = true

    Button("One").onTap { }.id("one").onKey("Escape", when: open) { open = false }
}"#;
    let mut page = Page::open(source, SIZE);
    page.key("tab");
    assert_eq!((page.key("escape"), page.focus().as_str()), (Taken::Used, "one"));
    assert_eq!((page.key("escape"), page.focus().as_str()), (Taken::Used, ""));
    assert_eq!(page.key("escape"), Taken::Unused);
}

#[test]
fn the_menu_key_opens_the_nearest_menu() {
    let source = r#"component Page {
    state log: [string] = []

    VStack(alignment: .center) {
        HStack {
            Rectangle().frame(width: 100, height: 40)
            Button { Rectangle().frame(width: 60, height: 20) }.id("in")
        }
        .justify(.center)
        .frame(width: 200, height: 40)
        .onMenu { e => log.append("\(e.x) \(e.y)") }
        .onTap { }
        .id("row")
        Text("Named")
            .onTap { }
            .onAccessibilityAction(["Archive"]) { log.append("archive") }
            .id("named")
        Text("Plain").onTap { }.id("plain")
        Button("Off").onTap { }.onMenu { log.append("off") }.id("off")
    }.justify(.center).onMenu { log.append("page") }
}
"#;
    let mut page = Page::open(source, SIZE);
    assert_eq!(page.key("menu"), Taken::Unused, "nothing has focus");
    for (id, taken) in [
        ("row", Taken::Used),
        ("in", Taken::Used),
        ("named", Taken::Unused),
        ("plain", Taken::Used),
        ("off", Taken::Used),
    ] {
        page.key("tab");
        assert_eq!((page.focus().as_str(), page.key("menu")), (id, taken), "{id}");
    }
    let log = page.get("log");
    assert_eq!(log, r#"["100 20" "150 20" "page" "off"]"#);
    assert!(page.press_with("menu", 0, true, true));
    assert_eq!(page.get("log"), log, "held");
}

#[test]
fn what_is_inside_a_row_is_a_stop_but_its_switch_is_the_row_s() {
    let source = r#"component Page {
    state on = false
    state level = 0.5

    VStack(spacing: 8, alignment: .center) {
        HStack(spacing: 8) {
            Text("Sound")
            Toggle($on).id("switch")
            Button("i").onTap { }.id("info")
            Slider($level).id("level")
        }.onTap { on = !on }.id("row")
        HStack(spacing: 8) { Toggle($on).id("own") }.id("plain")
        Progress(0.5).id("progress")
        VStack(spacing: 8, alignment: .center) {
            Button("Hidden").onTap { }.id("hidden")
            Text { Span("a").link("b") }.id("links")
        }.accessibility("", hidden: true)
        Text("Held").onLongPress { }.id("held")
    }.justify(.center)
}"#;
    assert_eq!(around(&mut Page::open(source, SIZE)), ["row", "info", "level", "own", "held"]);
}

#[test]
fn a_span_whose_link_is_empty_is_no_stop() {
    let source = r#"component Page {
    state log: [string] = []
    let parts = [Span(text: "go to ", link: ""), Span(text: "site", link: "https://a.b")]
    let none = [Span(text: "nothing", link: "")]

    VStack(spacing: 8, alignment: .center) {
        Text(spans: parts).id("parts")
        Text(spans: none).id("none")
        Text { Span("plain").link("") }.id("spans")
        Button("End").onTap { }.id("end")
    }.justify(.center).onLink { url => log.append(url) }
}
"#;
    let mut page = Page::open(source, SIZE);
    assert_eq!(around(&mut page), ["parts:1", "end"]);
    page.view.focus(To::Nothing);
    page.key("tab");
    page.key("return");
    assert_eq!(page.get("log"), r#"["https://a.b"]"#);
}

#[test]
fn only_the_page_of_a_pager_that_shows_has_stops() {
    let source = r#"component Page(gone: bool = true) {
    state at = 0

    VStack(spacing: 8, alignment: .center) {
        Pager($at) {
            Button("None").onTap { }.hidden(gone).id("none")
            Group { for i in range(3) { Two(i) } }
        }.frame(width: 200, height: 100)
        Button("After").onTap { }.id("after")
    }.justify(.center)
}

component Two(i: int) {
    VStack(spacing: 8, alignment: .center) {
        Button("A").onTap { }.id("a\(i)")
        Button("B").onTap { }.id("b\(i)")
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    assert_eq!(around(&mut page), ["a0", "b0", "after"]);
    set(&mut page, "at", "1");
    assert_eq!(around(&mut page), ["a1", "b1", "after"]);
    set(&mut page, "gone", "false");
    assert_eq!(around(&mut page), ["a0", "b0", "after"], "one more page before it");
    set(&mut page, "at", "2");
    page.key("tab");
    assert_eq!(page.focus(), "a1");
    set(&mut page, "at", "3");
    assert_eq!(page.focus(), "a2", "what had focus isn't shown any more");
}

#[test]
fn focus_leaves_a_list_with_the_page_of_a_pager_it_is_on() {
    let source = r#"component Page {
    state at = 1

    VStack(spacing: 8, alignment: .center) {
        Pager($at) {
            Button("None").onTap { }.id("none")
            ScrollView {
                List {
                    for i in range(3) {
                        Button("Row").onTap { }.id("row\(i)")
                    }
                }
            }
        }.frame(width: 200, height: 100)
        Button("After").onTap { }.id("after")
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    page.key("tab");
    page.key("down");
    assert_eq!(page.focus(), "row1");
    set(&mut page, "at", "0");
    assert_eq!(page.focus(), "after");
}

#[test]
fn a_list_that_is_gone_is_not_asked_to_scroll() {
    let source = r#"component Page(shown: bool = true) {
    VStack(spacing: 8, alignment: .center) {
        if shown {
            ScrollView {
                List {
                    for i in range(50) {
                        Button("Row").onTap { }.id("row\(i)")
                    }
                }
            }.frame(height: 100)
        }
    }.justify(.center)
}"#;
    let mut page = Page::open_quiet(source, SIZE);
    page.key("tab");
    page.took();
    page.view.key(&Key { name: "end", modifiers: 0, field: 0, down: true, repeats: false, sends: false }).unwrap();
    page.view.update(page.now);
    let shown = page.view.slot("shown").unwrap();
    page.view.set(shown, Value::Bool(false));
    page.view.update(page.now);
    page.update();
    assert!(page.took().iter().all(|e| !e.starts_with("scroll")));
}

#[test]
fn the_item_says_that_it_has_focus_in_the_same_update() {
    let mut page = Page::open(FORM, SIZE);
    page.view.focus(To::First);
    assert!(page.view.needs_update());
    page.view.update(page.now);
    let flags = |page: &Page, id: &str| {
        let drawing = page.view.drawing().unwrap();
        let at = drawing.entries().iter().position(|e| &*drawing.look(e).name == id).unwrap();
        let change = drawing.changes().iter().find(|c| c.0 == at as u32).map_or(0, |c| c.1);
        let flags = drawing.look(&drawing.entries()[at]).flags & (IS_FOCUSED | TAKES_FOCUS | IS_DISABLED);
        (flags, change & CHANGE_CONTENT)
    };
    assert_eq!(flags(&page, "first"), (IS_FOCUSED | TAKES_FOCUS, CHANGE_CONTENT));
    assert!(!page.view.needs_update());
    set(&mut page, "shown", "false");
    assert_eq!(flags(&page, "first"), (IS_FOCUSED | TAKES_FOCUS, 0));
    assert_eq!(flags(&page, "text"), (TAKES_FOCUS, 0));
}

struct Random(u64);

impl Random {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

fn items(random: &mut Random, depth: usize, count: &mut usize, out: &mut String) {
    for _ in 0..1 + random.below(4) {
        *count += 1;
        let n = *count;
        let s = random.below(4);
        match random.below(if depth == 0 { 7 } else { 11 }) {
            0 | 1 => _ = writeln!(out, r#"Button("b").onTap {{ log.append({n}) }}.disabled(s{s} == 2).id("i{n}")"#),
            2 => _ = writeln!(out, r#"Text("t").id("i{n}")"#),
            3 => _ = writeln!(out, r#"TextField($name, placeholder: "").frame(width: 40, height: 20).id("i{n}")"#),
            4 => {
                let spans = format!(r#"Span("a") Span("b").link("c{n}") Span("d").link("e")"#);
                _ = writeln!(out, r#"Text {{ {spans} }}.id("i{n}")"#);
            }
            5 => {
                let radio = format!("RadioButton($picked, {n})");
                let control = ["Toggle($on)", "CheckBox($on)", &radio][n % 3];
                _ = writeln!(out, r#"{control}.id("i{n}")"#);
            }
            6 => _ = writeln!(out, r#"Text("t").onTap {{ s{s} = (s{s} + 1) % 3 }}.id("i{n}")"#),
            7 => {
                _ = writeln!(out, "if s{s} != 1 {{");
                items(random, depth - 1, count, out);
                out.push_str("}\n");
            }
            8 => {
                out.push_str("HStack(spacing: 8) {\n");
                items(random, depth - 1, count, out);
                _ = writeln!(out, r#"}}.onTap {{ log.append({n}) }}.id("i{n}")"#);
            }
            9 => {
                _ = writeln!(out, "for r in range(s{s} + 1) {{");
                items(random, depth - 1, count, out);
                out.push_str("}\n");
            }
            _ => {
                out.push_str("VStack(spacing: 8, alignment: .center) {\n");
                items(random, depth - 1, count, out);
                _ = writeln!(out, r#"}}.accessibility("", role: .group, hidden: s{s} == 0).disabled(s{s} == 1)"#);
            }
        }
    }
}

#[test]
fn random_pages_keep_focus_where_it_can_be() {
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let mut moved = 0;
    for round in 0..300 {
        let mut body = String::new();
        items(&mut random, 3, &mut 0, &mut body);
        let source = format!(
            r#"component Page {{
    state log: [int] = []
    state name = ""
    state on = false
    state picked = 0
    state s0 = 0
    state s1 = 0
    state s2 = 0
    state s3 = 0

    VStack(spacing: 8, alignment: .center) {{
{body}    }}.justify(.center)
}}"#
        );
        let mut page = Page::open(&source, SIZE);
        for step in 0..30 {
            let before = page.view.focused();
            let what = random.below(8);
            match what {
                0..=2 => _ = page.key(["tab", "shift+tab"][random.below(2) as usize]),
                3 if page.keyboard == 0 => _ = page.key(["space", "return", "menu"][random.below(3) as usize]),
                4..=6 => {
                    let slot = page.view.slot(&format!("s{}", random.below(4))).unwrap();
                    page.view.set(slot, Value::Int(random.below(3) as i64));
                    page.update();
                }
                _ => {
                    let point = (random.below(400) as f64, random.below(600) as f64);
                    for action in [DOWN, UP] {
                        let p = Pointer { action, clicks: 1, x: point.0, y: point.1, time: 10.0, ..Pointer::default() };
                        page.view.pointer(&p);
                    }
                    page.update();
                }
            }
            let context = || format!("round {round}, step {step}\n{source}");
            let stops = page.view.stops();
            if let Some(at) = page.view.focused() {
                let drawing = page.view.drawing().unwrap();
                let off = drawing.look_of(at.item).is_some_and(|l| l.flags & IS_DISABLED != 0);
                assert!(drawing.entries().iter().any(|e| e.id == at.id && !drawing.leaving(e)), "{}", context());
                assert!(off || stops.contains(&at), "{}", context());
                moved += u32::from(before.is_some() && before != Some(at));
                page.focus();
            } else if before.is_some() && what > 2 {
                assert!(stops.is_empty(), "{}", context());
            }
            assert!(!page.view.needs_update(), "{}", context());
        }
        let stops = page.view.stops();
        let named = |page: &Page| -> Vec<(String, u32)> {
            let drawing = page.view.drawing().unwrap();
            let name = |item| drawing.look_of(item).unwrap().name.to_string();
            page.view.stops().iter().map(|s| (name(s.item), s.part)).collect()
        };
        let mut now = source.clone();
        for name in ["picked", "s0", "s1", "s2", "s3"] {
            now = now.replace(&format!("state {name} = 0"), &format!("state {name} = {}", page.get(name)));
        }
        assert_eq!(named(&page), named(&Page::open(&now, SIZE)), "round {round}, as a new page\n{now}");
        page.keyboard = 0;
        for (name, end, start) in [("tab", Taken::LeavesForward, To::First), ("shift+tab", Taken::LeavesBack, To::Last)]
        {
            let mut seen = Vec::new();
            page.view.focus(To::Nothing);
            if page.view.focus(start) != 0 {
                page.update();
                loop {
                    seen.push(page.view.focused().unwrap());
                    assert!(seen.len() <= stops.len(), "round {round}\n{source}");
                    if page.key(name) == end {
                        break;
                    }
                }
            }
            if name == "shift+tab" {
                seen.reverse();
            }
            assert_eq!(seen, stops, "round {round}\n{source}");
        }
    }
    assert!(moved > 500, "{moved}");
}

#[test]
fn a_disabled_item_keeps_focus_only_while_it_could_have_it() {
    let source = r#"component Page(off: bool = false, none: bool = false, one: bool = false) {
    VStack(spacing: 8, alignment: .center) {
        Button("a").onTap { }.disabled(off).accessibility("a", role: .button, hidden: none).id("a")
        Text {
            Span("b").link("c")
            Span(" d").link(one ? "c" : "e")
        }.disabled(off).id("links")
        Button("z").onTap { }.id("z")
    }.justify(.center)
}"#;
    let set = |page: &mut Page, name: &str| {
        let slot = page.view.slot(name).unwrap();
        page.view.set(slot, Value::Bool(true));
        page.update();
    };
    let mut page = Page::open(source, SIZE);
    page.key("tab");
    set(&mut page, "off");
    assert_eq!(page.focus(), "a");
    set(&mut page, "none");
    assert_eq!(page.focus(), "z");
    let mut page = Page::open(source, SIZE);
    for _ in 0..3 {
        page.key("tab");
    }
    set(&mut page, "off");
    assert_eq!(page.focus(), "links:1");
    set(&mut page, "one");
    assert_eq!(page.focus(), "z");
}

#[test]
fn tab_passes_a_view_that_is_not_focusable_and_a_press_on_it_leaves_the_keyboard() {
    let source = r#"component Page {
    VStack {
        Button("On").onTap { }.id("on")
        Button("Off").onTap { }.focusable(false).id("off")
    }
}"#;
    let mut page = Page::open(source, SIZE);
    page.key("tab");
    let flags = click(&mut page, "off");
    assert_eq!((flags & FOCUSES, page.focus()), (0, "on".into()), "a press leaves the keyboard where it was");
    assert_eq!(around(&mut page), ["on"], "Tab passes it");
}

fn focus_on(page: &mut Page, name: &str) {
    let id = page.id(name);
    page.view.focus(To::Item(id, WHOLE));
    page.update();
}

#[test]
fn what_tab_passes_is_reached_by_the_page_and_gives_tab_the_way_on() {
    let source = r#"component Page(skips: bool = true) {
    state log: [string] = []

    VStack(spacing: 0) {
        Button("One").onTap { }.id("one")
        Button("Two").onTap { log.append("two") }.focusable(!skips).id("two")
        Text { Span("terms").link("https://a.b") }.focusable(false).id("text")
        VStack { Button("In").onTap { }.id("in") }.focusable(false)
        Button("Last").onTap { ui.focus("two") }.focusable().id("last")
    }
}"#;
    let mut page = Page::open(source, SIZE);
    assert_eq!(around(&mut page), ["one", "in", "last"]);
    page.key("shift+tab");
    page.key("space");
    assert_eq!(page.focus(), "two", "ui.focus reaches it");
    page.key("space");
    assert_eq!(page.get("log"), r#"["two"]"#);
    page.key("tab");
    assert_eq!(page.focus(), "in", "Tab goes on from it");
    page.key("shift+tab");
    assert_eq!(page.focus(), "one");
    set(&mut page, "skips", "false");
    assert_eq!(around(&mut page), ["one", "two", "in", "last"]);
}

#[test]
fn the_arrows_reach_a_row_that_tab_passes() {
    let source = r#"component Page(passed: [int] = [0, 1]) {
    VStack(spacing: 0) {
        Button("Before").onTap { }.id("before")
        List(spacing: 0) {
            for r in [0, 1, 2, 3] {
                Button("Row").onTap { }.focusable(!passed.contains(r)).frame(height: 30).id("\(r)")
            }
        }
        Button("After").onTap { }.id("after")
    }
}"#;
    let mut page = Page::open(source, SIZE);
    assert_eq!(around(&mut page), ["before", "2", "after"], "the list's stop is a row that Tab takes");
    page.key("shift+tab");
    page.key("shift+tab");
    page.key("up");
    assert_eq!(page.focus(), "1", "the arrows reach the others");
    page.key("tab");
    assert_eq!(page.focus(), "after");
    page.key("shift+tab");
    assert_eq!(page.focus(), "2");
    set(&mut page, "passed", "[0, 1, 2, 3]");
    assert_eq!(around(&mut page), ["before", "after"], "no row is left for Tab");
    focus_on(&mut page, "3");
    page.key("up");
    assert_eq!(page.focus(), "2", "the arrows go on from one of them");
}

#[test]
fn an_arrow_takes_the_stop_of_a_row_before_a_view_that_tab_passes() {
    let source = r#"component Page {
    ScrollView {
        List(spacing: 0) {
            for r in [0, 1, 2, 3, 4] {
                HStack {
                    Button("x").onTap { }.focusable(false).id("x\(r)")
                    Button("open").onTap { }.id("open\(r)")
                }.id("row\(r)")
            }
        }
    }.frame(height: 200)
}"#;
    let mut page = Page::open(source, SIZE);
    page.key("tab");
    page.key("down");
    assert_eq!(page.focus(), "open1");
    for (asked, given) in [("row3", "open3"), ("x3", "x3")] {
        focus_on(&mut page, asked);
        assert_eq!(page.focus(), given, "{asked}");
    }
}

#[test]
fn tab_goes_on_from_a_click_in_a_row_that_it_passes() {
    let source = r#"component Page {
    VStack(spacing: 0) {
        Button("Before").onTap { }.id("before")
        ScrollView {
            List(spacing: 0) {
                for r in [0, 1, 2, 3, 4, 5, 6, 7] {
                    HStack {
                        Text("t").id("text\(r)")
                        Button("x").onTap { }.focusable(r % 2 == 0).id("x\(r)")
                    }
                }
            }
        }.frame(height: 300)
        Button("After").onTap { }.id("after")
    }
}"#;
    for (key, to) in [("tab", "x4"), ("shift+tab", "before")] {
        let mut page = Page::open(source, SIZE);
        let flags = click(&mut page, "text3");
        page.give_keyboard(flags);
        page.key(key);
        assert_eq!(page.focus(), to, "{key}");
    }
}

#[test]
fn the_focus_goes_past_a_view_that_tab_passes_when_the_view_with_it_goes_from_a_row() {
    let row = r#"HStack {
        if r != gone { Button("a").onTap { }.id("a\(r)") }
        Button("b").onTap { }.focusable(false).id("b\(r)")
        Button("c").onTap { }.id("c\(r)")
    }"#;
    for list in ["List(spacing: 0)", "VStack(spacing: 0)"] {
        let source = format!("component Page(gone: int = -1) {{ {list} {{ for r in [0, 1, 2] {{ {row} }} }} }}");
        let mut page = Page::open(&source, SIZE);
        page.key("tab");
        page.key("down");
        while page.focus() != "a1" {
            page.key("tab");
        }
        set(&mut page, "gone", "1");
        assert_eq!(page.focus(), "c1", "{list}");
    }
}

#[test]
fn an_item_says_that_tab_passes_it() {
    let source = r#"component Page(passed: bool = true) {
    VStack {
        Button("One").onTap { }.focusable(!passed).id("one")
        Button("Two").onTap { }.id("two")
        Text("Plain").focusable(false).id("plain")
    }
}"#;
    let mut page = Page::open(source, SIZE);
    let flags = |page: &Page, name: &str| {
        let id = page.id(name);
        let drawing = page.view.drawing().unwrap();
        let item = drawing.entries().iter().find(|e| e.id == id).unwrap().item;
        drawing.look_of(item).unwrap().flags & (TAKES_FOCUS | TAB_PASSES)
    };
    assert_eq!(["one", "two", "plain"].map(|n| flags(&page, n)), [TAKES_FOCUS | TAB_PASSES, TAKES_FOCUS, 0]);
    set(&mut page, "passed", "false");
    assert_eq!(flags(&page, "one"), TAKES_FOCUS);
}

#[test]
fn a_surface_has_the_keyboard_only_while_it_is_focusable() {
    let source = r#"component Page(open: bool = true) {
    VStack {
        Button("One").onTap { }.id("one")
        Surface("map").focusable(open).frame(width: 40, height: 40).id("own")
    }
}"#;
    let mut page = Page::open(source, SIZE);
    assert_eq!(around(&mut page), ["one", "own"]);
    focus_on(&mut page, "own");
    assert_eq!(page.focus(), "own");
    assert_eq!(click(&mut page, "own") & FOCUSES, 0, "the app's own view takes the keyboard itself");
    set(&mut page, "open", "false");
    assert_ne!(page.focus(), "own");
    assert_eq!(around(&mut page), ["one"]);
}
