use loom_page::drawing::Content;
use loom_page::keys::Taken;
use loom_page::pointer::{DOWN, Pointer, UP};
use loom_page::view::{Event, To, WHOLE};
use loom_page::{Value, json};

use crate::page::Page;

const SIZE: (f64, f64) = (300.0, 400.0);
const CHATS: &str = r#"component Page(rows: [int] = []) {
    state log: [int] = []

    VStack(alignment: .center) {
        Button("Top").onTap { }.frame(height: 40).id("top")
        ScrollView {
            List {
                for r in rows key r {
                    Text("row \(r)")
                        .frame(width: 300, height: 40)
                        .onTap { log.append(r) }
                        .id("r\(r)")
                }
            }
        }.frame(height: 320).id("list")
        Button("Bottom").onTap { }.frame(height: 40).id("bottom")
    }.justify(.center)
}
"#;

fn chats(count: i64) -> Page {
    let mut page = Page::open(CHATS, SIZE);
    page.give_rows("rows", (0..count).collect());
    page
}

fn set(page: &mut Page, name: &str, value: &str) {
    let slot = page.view.slot(name).unwrap();
    page.view.set(slot, json::read(value.as_bytes(), 1 << 16, 8, false).unwrap());
    page.update();
}

fn scroll(page: &mut Page, to: f64) {
    let id = page.id("list");
    page.view.scrolled(id, to, to);
    page.update();
    page.took();
}

fn offset(page: &Page) -> f64 {
    let item = item(page, "list");
    page.view.layout().unwrap().target(item).unwrap()
}

fn item(page: &Page, name: &str) -> u32 {
    let drawing = page.view.drawing().unwrap();
    drawing.entries().iter().find(|e| &*drawing.look(e).name == name).unwrap_or_else(|| panic!("no {name}")).item
}

fn shows(page: &Page, name: &str) -> bool {
    let (start, length, room) = page.view.layout().unwrap().place_in_scroll(item(page, name), false).unwrap();
    start >= -0.5 && start + length <= room + 0.5
}

fn focus_on(page: &mut Page, name: &str) {
    let id = page.id(name);
    assert_ne!(page.view.focus(To::Item(id, WHOLE)), 0);
    page.update();
}

fn click(page: &mut Page, name: &str) {
    let (id, now) = (page.id(name), page.now);
    let c = page.view.corners(id, now).unwrap();
    for action in [DOWN, UP] {
        let (x, y) = ((c[0].0 + c[2].0) / 2.0, (c[0].1 + c[2].1) / 2.0);
        page.view.pointer(&Pointer { action, clicks: 1, x, y, time: now, ..Pointer::default() });
    }
    page.update();
}

#[test]
fn down_reaches_the_last_of_a_thousand_rows() {
    let mut page = chats(1000);
    page.key("tab");
    page.key("tab");
    for row in 0..1000 {
        assert_eq!(page.focus(), format!("r{row}"));
        assert!(shows(&page, &format!("r{row}")), "{row}");
        assert!(page.view.drawing().unwrap().entries().len() < 80);
        assert_eq!(page.key("down"), Taken::Used);
    }
    assert_eq!(page.focus(), "r999");
    assert_eq!(page.key("tab"), Taken::Used);
    assert_eq!(page.focus(), "bottom");
    page.key("shift+tab");
    assert_eq!(page.focus(), "r999", "the row that had it");
    for row in (0..1000).rev() {
        assert_eq!(page.focus(), format!("r{row}"));
        page.key("up");
    }
    assert_eq!(page.focus(), "r0");
    page.key("shift+tab");
    assert_eq!(page.focus(), "top");
}

#[test]
fn down_goes_on_into_rows_that_come_later() {
    let mut page = chats(50);
    focus_on(&mut page, "r0");
    let mut given = 50;
    for row in 1..1000 {
        page.key("down");
        assert_eq!(page.focus(), format!("r{row}"));
        if row + 5 == given && given < 1000 {
            if given % 100 == 0 {
                page.give_rows("rows", (0..given + 50).collect());
            } else {
                page.edit_rows(given as usize, 0, &(given..given + 50).collect::<Vec<_>>());
                page.update();
            }
            given += 50;
            assert_eq!(page.focus(), format!("r{row}"));
        }
    }
}

#[test]
fn home_end_and_the_page_keys_move_in_the_list() {
    let mut page = chats(1000);
    focus_on(&mut page, "r0");
    page.took();
    page.key("pageDown");
    assert_eq!((page.focus().as_str(), offset(&page)), ("r7", 0.0), "the last that shows");
    page.key("pageDown");
    assert_eq!(page.focus(), "r14");
    page.key("pageUp");
    assert_eq!(page.focus(), "r7");
    page.key("end");
    assert_eq!((page.focus().as_str(), offset(&page)), ("r999", 1000.0 * 40.0 - 320.0));
    page.key("home");
    assert_eq!((page.focus().as_str(), offset(&page)), ("r0", 0.0));
    assert_eq!(page.key("pageUp"), Taken::Used);
    assert_eq!(page.focus(), "r0");
}

#[test]
fn the_focused_row_stays_however_far_the_list_scrolls() {
    let mut page = chats(1000);
    focus_on(&mut page, "r3");
    let id = page.view.focused().unwrap().id;
    for to in [2000.0, 30_000.0, 39_680.0, 400.0, 20_000.0] {
        scroll(&mut page, to);
        assert_eq!(page.view.focused().unwrap().id, id);
        assert!(page.view.drawing().unwrap().entries().len() < 80);
    }
    page.key("down");
    assert_eq!(page.focus(), "r4");
    assert!(shows(&page, "r4"));
    scroll(&mut page, 20_000.0);
    page.key("space");
    assert_eq!(page.get("log"), "[4]");
    page.key("tab");
    page.key("shift+tab");
    assert_eq!(page.focus(), "r4", "Tab comes back to it");
    assert!(shows(&page, "r4"));
}

#[test]
fn keys_before_an_update_are_counted() {
    let mut page = chats(1000);
    focus_on(&mut page, "r3");
    scroll(&mut page, 20_000.0);
    for _ in 0..100 {
        assert!(page.press_with("down", 0, true, true));
    }
    assert!(page.press_with("return", 0, true, false));
    assert!(page.press_with("down", 0, true, false));
    assert!(page.press_with("space", 0, true, false));
    assert_eq!(page.get("log"), "[]", "not the row it was on");
    page.update();
    assert_eq!((page.focus().as_str(), page.get("log").as_str()), ("r104", "[103 104]"));

    scroll(&mut page, 20_000.0);
    page.press_with("up", 0, true, false);
    page.press_with("tab", 0, true, false);
    page.update();
    assert_eq!(page.focus(), "bottom");
    page.key("shift+tab");
    assert_eq!(page.focus(), "r103");

    scroll(&mut page, 20_000.0);
    page.press_with("up", 0, true, false);
    page.press_with("escape", 0, true, false);
    page.update();
    assert_eq!(page.focus(), "");
}

#[test]
fn rows_that_change_take_focus_with_them() {
    let mut page = chats(1000);
    focus_on(&mut page, "r5");
    scroll(&mut page, 20_000.0);
    page.edit_rows(0, 0, &[2000, 2001]);
    page.update();
    assert_eq!(page.focus(), "r5");
    page.edit_rows(500, 10, &[]);
    page.update();
    assert_eq!(page.focus(), "r5");
    page.edit_rows(7, 1, &[]);
    page.update();
    assert_eq!(page.focus(), "r6", "the next one, which was built with it or is read again");

    focus_on(&mut page, "top");
    scroll(&mut page, 4000.0);
    let name = page.rows()[102];
    focus_on(&mut page, &format!("r{name}"));
    let id = page.view.focused().unwrap().id;
    page.edit_rows(102, 1, &[]);
    page.edit_rows(0, 0, &[name]);
    page.update();
    if page.view.focused().unwrap().id != id {
        assert_ne!(page.focus(), "", "a row that moved far may be a new one");
    }
    page.give_rows("rows", vec![]);
    assert_eq!(page.focus(), "bottom", "the list is empty");
}

#[test]
fn tab_enters_at_the_selected_row_or_the_first_that_shows() {
    let source = r#"component Page(picked: int = -1) {
    VStack(alignment: .center) {
        Button("Top").onTap { }.id("top")
        ScrollView {
            List {
                for r in range(300) {
                    Text("row \(r)")
                        .frame(width: 200, height: 40)
                        .onTap { }
                        .accessibility("", selected: r == picked)
                        .id("r\(r)")
                }
            }
        }.frame(height: 200).id("list")
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    set(&mut page, "picked", "2");
    page.key("tab");
    page.key("tab");
    assert_eq!(page.focus(), "r2");

    let mut page = Page::open(source, SIZE);
    scroll(&mut page, 4010.0);
    page.key("tab");
    page.key("tab");
    assert_eq!(page.focus(), "r101", "all of it shows");
}

#[test]
fn tab_goes_into_the_row_and_then_out_of_the_list() {
    let source = r#"component Page {
    state log: [int] = []

    VStack(alignment: .center) {
        ScrollView {
            List {
                Text("Head").frame(height: 30)
                for r in range(100) {
                    if r % 3 == 1 {
                        Text("plain \(r)").frame(height: 40).id("p\(r)")
                    } else {
                        HStack(spacing: 8) {
                            Text("row")
                            Button("i").onTap { log.append(r) }.id("i\(r)")
                            Button("x").onTap { }.id("x\(r)")
                        }.justify(.center).frame(width: 200, height: 40).onTap { }.id("r\(r)")
                    }
                }
            }
        }.frame(height: 200).id("list")
        Button("After").onTap { }.id("after")
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    let mut went = Vec::new();
    for key in ["tab", "tab", "down", "down", "up", "tab", "tab", "tab", "shift+tab", "down", "shift+tab", "tab"] {
        page.key(key);
        went.push(page.focus());
    }
    assert_eq!(went, ["r0", "i0", "r2", "r3", "r2", "i2", "x2", "after", "x2", "r3", "", "r3"]);
    click(&mut page, "p1");
    page.key("tab");
    assert_eq!(page.focus(), "r2", "the first stop after what was clicked");
    click(&mut page, "r3");
    page.key("tab");
    page.key("shift+tab");
    assert_eq!(page.focus(), "i3", "the middle of the row is a button");
    page.key("space");
    page.key("down");
    page.key("down");
    assert_eq!((page.focus().as_str(), page.get("log").as_str()), ("r6", "[3 3]"));
}

fn walk(page: &mut Page, key: &str, most: usize) -> Vec<String> {
    let mut out = Vec::new();
    while page.key(key) == Taken::Used && out.len() < most {
        out.push(page.focus());
        assert_eq!(page.keyboard != 0, page.focus().starts_with("field"), "{}", page.focus());
    }
    out
}

#[test]
fn tab_goes_on_to_the_next_row_from_one_that_keeps_the_arrows() {
    let source = r#"component Page {
    state name = ""
    state level = 0.5

    VStack(spacing: 8, alignment: .center) {
        ScrollView {
            List {
                Button("A").onTap { }.id("a")
                TextField($name, placeholder: "Search").id("field")
                Button("B").onTap { }.id("b")
                Button("C").onTap { }.id("c")
            }
        }.frame(height: 100)
        ScrollView(.horizontal) {
            List(.horizontal) {
                Slider($level).id("slider")
                Button("D").onTap { }.id("d")
            }
        }.frame(height: 50)
        ScrollView {
            List {
                for i in range(2) {
                    VStack(spacing: 8, alignment: .center) {
                        List { Button("Row").onTap { }.id("row\(i)") }
                    }
                }
            }
        }.frame(height: 100)
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    assert_eq!(walk(&mut page, "tab", 9), ["a", "slider", "d", "row0", "row1"]);
    focus_on(&mut page, "a");
    page.key("down");
    assert_eq!(page.focus(), "field");
    page.keyboard = page.id("field");
    assert_eq!(walk(&mut page, "tab", 9), ["b", "d", "row1"], "a list is entered where it was left");
    focus_on(&mut page, "field");
    page.keyboard = page.id("field");
    assert_eq!(walk(&mut page, "shift+tab", 9), ["a"]);
}

#[test]
fn tab_from_field_to_field_goes_through_rows_that_are_not_built() {
    let source = r#"component Page(rows: [int] = []) {
    state name = ""

    VStack(spacing: 8, alignment: .center) {
        ScrollView {
            List {
                for r in rows key r {
                    TextField($name, placeholder: "Name").id("field\(r)")
                }
            }
        }.frame(height: 100)
        Button("After").onTap { }.id("after")
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    page.give_rows("rows", (0..100).collect());
    let mut all: Vec<String> = (0..100).map(|i| format!("field{i}")).collect();
    let there = walk(&mut page, "tab", 200);
    assert_eq!(there[..100], all);
    assert_eq!(there[100..], ["after"]);
    assert_eq!(page.key("shift+tab"), Taken::Used);
    assert_eq!(page.focus(), "after");
    assert_eq!(page.key("shift+tab"), Taken::Used);
    all.reverse();
    assert_eq!(page.focus(), all[0]);
    assert_eq!(walk(&mut page, "shift+tab", 200), all[1..]);
}

#[test]
fn all_four_arrows_move_in_a_grid() {
    let source = r#"component Page {
    state taps: [int] = []

    VStack(spacing: 8, alignment: .center) {
        ScrollView {
            List(columns: 4) {
                for r in range(403) {
                    Rectangle().frame(height: 50).onTap { taps.append(r) }.id("g\(r)")
                }
            }
        }.frame(width: 200, height: 200).id("list")
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    let mut went = Vec::new();
    for key in ["tab", "right", "down", "down", "left", "left", "up", "right", "right", "end", "up", "down", "home"] {
        assert_eq!(page.key(key), Taken::Used);
        went.push(page.focus());
    }
    assert_eq!(went, ["g0", "g1", "g5", "g9", "g8", "g7", "g3", "g4", "g5", "g402", "g398", "g402", "g0"]);
    page.key("right");
    page.key("pageDown");
    assert_eq!(page.focus(), "g13");
    scroll(&mut page, 4000.0);
    assert_eq!(page.focus(), "g13");
    assert!(page.view.drawing().unwrap().entries().len() < 100);
    page.key("down");
    assert_eq!((page.focus().as_str(), shows(&page, "g17")), ("g17", true));
    for _ in 0..200 {
        page.key("down");
    }
    assert_eq!(page.focus(), "g401");
}

#[test]
fn a_list_across_uses_left_and_right() {
    let source = r#"component Page {
    state keys: [string] = []

    ScrollView {
        List {
            for s in range(3) {
                ScrollView(.horizontal) {
                    List(.horizontal) {
                        for r in range(100) {
                            Rectangle().frame(width: 50, height: 50).onTap { }.id("s\(s)-\(r)")
                        }
                    }
                }.frame(width: 200, height: 50).id("strip\(s)")
            }
        }
    }
    .frame(height: 400)
    .id("list")
    .onKey("Left") { keys.append("left") }
    .onKey("Right") { keys.append("right") }
    .onKey("Up") { keys.append("up") }
    .onKey("Down") { keys.append("down") }
    .onKey("Home") { keys.append("home") }
    .onKey("End") { keys.append("end") }
}
"#;
    let mut page = Page::open(source, SIZE);
    page.key("tab");
    for _ in 0..60 {
        page.key("right");
    }
    assert_eq!(page.focus(), "s0-60");
    page.key("down");
    assert_eq!(page.focus(), "s1-0");
    page.key("left");
    page.key("end");
    assert_eq!(page.focus(), "s1-99");
    page.key("up");
    assert_eq!(page.focus(), "s0-60", "each strip keeps its place");
    page.key("home");
    assert_eq!((page.focus().as_str(), page.get("keys").as_str()), ("s0-0", "[]"));
}

#[test]
fn a_header_that_sticks_doesn_t_cover_the_row() {
    let source = r#"component Page {
    ScrollView {
        List {
            for r in range(200) {
                if r % 10 == 0 {
                    Text("head").frame(width: 200, height: 30).sticky()
                } else {
                    Text("row").frame(width: 200, height: 40).onTap { }.id("r\(r)")
                }
            }
        }
    }.contentInsets(top: 20, bottom: 10).frame(height: 300).id("list")
}"#;
    let mut page = Page::open(source, SIZE);
    page.key("tab");
    for _ in 0..60 {
        page.key("down");
    }
    assert_eq!(page.focus(), "r67");
    for _ in 0..40 {
        page.key("up");
        let (start, _, _) = page.view.layout().unwrap().place_in_scroll(item(&page, &page.focus()), false).unwrap();
        assert!(start >= 29.5, "{} at {start}", page.focus());
    }
}

#[test]
fn arrows_change_sliders_and_segments() {
    let source = r#"component Page(off: bool = false) {
    state level = 0.9
    state tab = 1
    state log: [string] = []

    VStack(spacing: 8, alignment: .center) {
        Slider($level).id("slider")
        Slider($level, step: 0.25).disabled(off).id("steps")
        Segments($tab) {
            Option(0) { Text("A") }
            Option(1) { Text("B") }
            Option(2) { Text("C") }
        }.id("tabs")
    }
    .justify(.center)
    .onKey("Left") { log.append("left") }
    .onKey("Shift+Left") { log.append("left") }
    .onKey("Right") { log.append("right") }
    .onKey("Home") { log.append("home") }
    .onKey("End") { log.append("end") }
    .onKey("PageUp") { log.append("pageUp") }
    .onKey("PageDown") { log.append("pageDown") }
}
"#;
    let mut page = Page::open(source, SIZE);
    page.key("tab");
    for _ in 0..4 {
        page.key("right");
    }
    assert_eq!(page.get("level"), format!("d{:x}", 1.0f64.to_bits()), "it stops at the end");
    page.key("pageUp");
    page.key("shift+left");
    page.key("tab");
    page.key("left");
    assert_eq!(page.get("level"), format!("d{:x}", 0.75f64.to_bits()));
    set(&mut page, "off", "true");
    assert_eq!(page.key("left"), Taken::Used);
    assert_eq!(page.get("level"), format!("d{:x}", 0.75f64.to_bits()), "disabled");
    page.key("tab");
    let mut went = Vec::new();
    for key in ["right", "right", "left", "home", "left", "end"] {
        page.key(key);
        went.push(page.get("tab"));
    }
    assert_eq!(went, ["2", "2", "1", "0", "0", "2"]);
    assert_eq!(page.get("log"), r#"["pageUp" "left"]"#);
    for key in ["home", "right", "right", "left"] {
        assert!(page.press_with(key, 0, true, false));
    }
    page.update();
    assert_eq!(page.get("tab"), "1", "keys before an update are counted");
}

#[test]
fn a_combo_box_opens_on_its_keys_and_arrows_choose_without_opening() {
    let source = r#"component Page {
    state ttl = 1
    state log: [int] = []

    VStack(spacing: 8, alignment: .center) {
        ComboBox(ttl) {
            Option(0) { Text("A") }
            Option(1) { Text("B") }
            Option(2) { Text("C") }
        }
        .onChange { now =>
            ttl = now
            log.append(now)
        }
        .id("box")
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    page.key("tab");
    assert_eq!(page.focus(), "box");
    let id = page.id("box");
    for key in ["return", "space", "f4", "option+down", "option+up"] {
        assert_eq!(page.key(key), Taken::Used, "{key}");
        assert_eq!(page.took(), [format!("Choose {{ id: {id} }}")], "{key}");
    }
    assert_eq!(page.key("ctrl+down"), Taken::Unused);
    let mut went = Vec::new();
    for key in ["down", "down", "up", "home", "end"] {
        page.key(key);
        went.push(page.get("ttl"));
    }
    assert_eq!(went, ["2", "2", "1", "0", "2"]);
    assert!(page.took().is_empty(), "arrows don't open it");
    page.view.changed(id, Value::Int(0), true).unwrap();
    page.update();
    assert_eq!(page.get("log"), "[2 1 0 2 0]");
    assert!(page.view.changed(id, Value::Int(3), true).is_err(), "there are three titles");
}

#[test]
fn what_takes_focus_scrolls_into_view_in_every_list_around_it() {
    let source = r#"component Page {
    VStack(spacing: 8, alignment: .center) {
        ScrollView {
            VStack(alignment: .center) {
                Rectangle().frame(width: 100, height: 1000)
                ScrollView(.horizontal) {
                    HStack {
                        Rectangle().frame(width: 900, height: 50)
                        Button("In").onTap { }.frame(width: 50, height: 50).id("in")
                    }
                }.frame(width: 200, height: 50).id("across")
                Rectangle().frame(width: 100, height: 1000)
                Text("tall").frame(width: 100, height: 900).onTap { }.id("tall")
            }
        }.frame(width: 200, height: 300).id("down")
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    page.key("tab");
    assert_eq!(page.took(), ["scroll #across 750", "scroll #down 758"]);
    page.key("tab");
    assert_eq!((page.focus().as_str(), page.took()), ("tall", vec!["scroll #down 2050".to_string()]));
    let down = page.id("down");
    page.view.scrolled(down, 2300.0, 2300.0);
    page.update();
    page.key("shift+tab");
    page.key("tab");
    page.took();
    page.view.scrolled(down, 2300.0, 2300.0);
    let tall = page.id("tall");
    page.view.focus(To::Item(tall, WHOLE));
    page.update();
    assert!(page.took().is_empty(), "it fills what shows");
}

struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

#[test]
fn random_keys_scrolls_and_edits_agree_with_the_rows() {
    let source = r#"component Page(rows: [int] = [], shown: bool = true) {
    VStack(alignment: .center) {
        Button("Top").onTap { }.frame(height: 20).id("top")
        ScrollView {
            List(spacing: 2) {
                for r in rows key r {
                    if r % 10 == 0 {
                        Text("head").frame(width: 200, height: 24).sticky()
                    } else if r % 5 == 0 {
                        Text("head").frame(width: 200, height: 24)
                    } else if r % 5 == 1 && shown {
                        Text("plain").frame(width: 200, height: 10 + r % 7 * 9)
                    } else {
                        Text("row").frame(width: 200, height: 20 + r % 11 * 5).onTap { }.id("r\(r)")
                    }
                }
            }
        }.frame(height: 360).id("list")
        Button("Bottom").onTap { }.frame(height: 20).id("bottom")
    }.justify(.center)
}
"#;
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let (mut arrows, mut kept) = (0, 0);
    for round in 0..60 {
        let mut page = Page::open(source, SIZE);
        let mut next = 1 + random.below(400) as i64;
        page.give_rows("rows", (0..next).collect());
        for step in 0..60 {
            let shown = page.get("shown") == "true";
            let stops = |row: i64| row % 5 != 0 && (row % 5 != 1 || !shown);
            let focused = page.focus().strip_prefix('r').map(|r| r.parse::<i64>().unwrap());
            let rows = page.rows();
            let at = focused.map(|f| rows.iter().position(|&r| r == f).unwrap());
            let context = format!("round {round}, step {step}, at {focused:?}");
            match random.below(12) {
                0 => _ = page.key(["tab", "shift+tab"][random.below(2)]),
                1..=5 => {
                    let key = ["down", "up", "home", "end", "pageDown", "pageUp"][random.below(6)];
                    let Some(at) = at else {
                        page.key("tab");
                        continue;
                    };
                    assert_eq!(page.key(key), Taken::Used, "{context}");
                    let now: i64 = page.focus()[1..].parse().unwrap();
                    let all: Vec<usize> = (0..rows.len()).filter(|&r| stops(rows[r])).collect();
                    let here = rows.iter().position(|&r| r == now).unwrap();
                    let expected = match key {
                        "down" => all.iter().copied().find(|&r| r > at).unwrap_or(at),
                        "up" => all.iter().copied().rfind(|&r| r < at).unwrap_or(at),
                        "home" => all[0],
                        "end" => all[all.len() - 1],
                        "pageDown" => {
                            assert!(here > at || at == all[all.len() - 1], "{context}");
                            here
                        }
                        _ => {
                            assert!(here < at || at == all[0], "{context}");
                            here
                        }
                    };
                    assert_eq!(here, expected, "{key}, {context}");
                    assert!(shows(&page, &format!("r{now}")), "{key}, {context}");
                    arrows += 1;
                }
                6..=8 => {
                    let most = page.view.layout().unwrap().length(item(&page, "list")).unwrap() - 360.0;
                    scroll(&mut page, random.below(1000) as f64 / 1000.0 * most.max(0.0));
                    if let Some(f) = focused {
                        assert_eq!(page.focus(), format!("r{f}"), "{context}");
                        kept += 1;
                    }
                }
                9 | 10 => {
                    let first = random.below(rows.len() + 1);
                    let removed = random.below(6).min(rows.len() - first);
                    let added: Vec<i64> = (next..next + random.below(6) as i64).collect();
                    next += added.len() as i64;
                    page.edit_rows(first, removed, &added);
                    page.update();
                    if let Some(at) = at {
                        if (first..first + removed).contains(&at) {
                            assert_ne!(page.focus(), format!("r{}", rows[at]), "{context}");
                        } else {
                            assert_eq!(page.focus(), format!("r{}", rows[at]), "{context}");
                        }
                    }
                }
                _ => set(&mut page, "shown", if shown { "false" } else { "true" }),
            }
            if let Some(spot) = page.view.focused() {
                assert!(page.view.stops().contains(&spot), "{context}");
            }
            assert!(page.view.drawing().unwrap().entries().len() < 260, "{context}");
        }
    }
    assert!(arrows > 500 && kept > 300, "{arrows} {kept}");
}

#[test]
fn a_list_where_nothing_takes_focus_is_passed() {
    let source = r#"component Page(rows: [int] = []) {
    VStack(spacing: 8, alignment: .center) {
        Button("Top").onTap { }.id("top")
        ScrollView {
            List {
                for r in rows {
                    if r == 0 {
                        Button("Only").onTap { }.id("only")
                    } else {
                        Text("row").frame(height: 40)
                    }
                }
            }
        }.frame(height: 200).id("list")
        Button("Bottom").onTap { }.id("bottom")
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    page.give_rows("rows", (1..5000).collect());
    page.key("tab");
    page.key("tab");
    assert_eq!(page.focus(), "bottom");
    page.give_rows("rows", (0..5000).collect());
    page.key("shift+tab");
    assert_eq!(page.focus(), "only");
    page.key("down");
    page.update();
    assert_eq!(page.focus(), "only", "nothing near takes it");
    assert_eq!(page.view.slots()[page.view.slot("rows").unwrap()].as_list().map(|l| l.len()), None);
    assert!(!matches!(page.view.slots()[page.view.slot("rows").unwrap()], Value::List(_)));
}

#[test]
fn the_ends_are_reached_while_rows_are_measured() {
    let source = r#"component Page(rows: [int] = []) {
    VStack(spacing: 8, alignment: .center) {
        ScrollView {
            List {
                for r in rows key r {
                    Rectangle().frame(width: 200, height: r < 100 ? 10 : 90).id("r\(r)")
                }
            }
        }.frame(height: 300).id("list")
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    page.give_rows("rows", (0..1000).collect());
    page.key("end");
    assert!(shows(&page, "r999"));
    page.key("home");
    assert!(shows(&page, "r0"));
}

#[test]
fn a_header_right_above_the_rows_lets_the_page_rest() {
    let source = r#"component Page(rows: [int] = []) {
    VStack(spacing: 8, alignment: .center) {
        ScrollView {
            List {
                for r in rows {
                    if r == 37 {
                        Text("head").frame(width: 200, height: 20).sticky()
                    } else {
                        Rectangle().frame(width: 200, height: 20).id("r\(r)")
                    }
                }
            }
        }.frame(height: 200).id("list")
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    page.give_rows("rows", (0..500).collect());
    for to in 0..120 {
        scroll(&mut page, 700.0 + 10.0 * to as f64);
    }
}

#[test]
fn a_list_outlives_the_lists_in_its_rows() {
    let source = r#"component Page(rows: [int] = [1], n: int = 1) {
    ScrollView {
        List {
            for r in rows {
                for k in range(n) {
                    Text("\(r) \(k)")
                }
            }
        }
    }
}"#;
    let mut page = Page::open(source, (400.0, 600.0));
    let set = |page: &mut Page, name: &str, value: Value| {
        let slot = page.view.slot(name).unwrap();
        page.view.set(slot, value);
        page.update();
    };
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    for _ in 0..300 {
        let mut rows: Vec<i64> = (0..random.below(30) as i64).collect();
        let from = random.below(8).min(rows.len());
        rows.rotate_left(from);
        set(&mut page, "rows", Value::list(rows.iter().copied().map(Value::Int).collect()));
        let n = random.below(4);
        set(&mut page, "n", Value::Int(n as i64));
        let drawing = page.view.drawing().unwrap();
        let texts = drawing.entries().iter().filter(|e| matches!(drawing.look(e).content, Content::Text(_))).count();
        assert_eq!(texts == 0, rows.is_empty() || n == 0, "{rows:?} {n}");
    }
}

#[test]
fn tab_from_a_field_goes_on_from_the_field_and_not_from_a_click() {
    let source = r#"component Page(rows: [int] = []) {
    state name = ""

    ScrollView {
        List {
            for r in rows key r {
                TextField($name, placeholder: "Name").id("field\(r)")
                Button("Go").onTap { }.frame(width: 200, height: 40).id("button\(r)")
            }
        }
    }.frame(height: 200).id("list")
}"#;
    let mut page = Page::open(source, SIZE);
    page.give_rows("rows", (0..100).collect());
    scroll(&mut page, 2000.0);
    focus_on(&mut page, "field30");
    page.keyboard = page.id("field30");
    click(&mut page, "button30");
    scroll(&mut page, 4000.0);
    assert_eq!(page.key("shift+tab"), Taken::Used);
    assert_eq!(page.focus(), "button29", "the row before is built for it");
    assert_eq!(page.view.stops(), [page.view.focused().unwrap()]);
}

#[test]
fn a_slider_takes_the_keys_that_xaml_s_does() {
    let source = r#"component Page {
    state level = 20.0
    state log: [string] = []

    ScrollView {
        VStack(spacing: 8, alignment: .center) {
            Slider($level, min: 10, max: 50, step: 5).id("slider")
            Rectangle().frame(width: 40, height: 2000)
        }
    }
    .id("page")
    .onKey("Up") { log.append("up") }
    .onKey("Down") { log.append("down") }
    .onKey("Home") { log.append("home") }
    .onKey("End") { log.append("end") }
}
"#;
    for right_to_left in [false, true] {
        let mut page = Page::open(source, SIZE);
        page.view.set_theme(loom_page::look::Theme { right_to_left, screen_reader: true, ..Default::default() });
        page.update();
        page.key("tab");
        page.took();
        let mut went = Vec::new();
        for key in ["up", "up", "down", "end", "up", "down", "home", "down", "up"] {
            assert_eq!(page.key(key), Taken::Used, "{key}");
            went.push(page.view.slots()[page.view.slot("level").unwrap()].as_double().unwrap());
        }
        assert_eq!(went, [25.0, 30.0, 25.0, 50.0, 50.0, 45.0, 10.0, 10.0, 15.0]);
        assert_eq!(page.get("log"), "[]", "the page hears none of them");
        assert!(page.took().is_empty(), "nothing scrolls");
        for key in ["up", "up", "end", "down"] {
            assert!(page.press(key));
        }
        page.update();
        assert_eq!(page.view.slots()[page.view.slot("level").unwrap()].as_double(), Some(45.0), "before an update too");
    }
}

#[test]
fn tab_goes_on_from_a_slider_in_a_list_to_the_next_row() {
    let source = r#"component Page {
    state level = 0.5

    VStack(spacing: 8, alignment: .center) {
        ScrollView {
            List {
                for r in range(40) {
                    Slider($level).frame(width: 100, height: 30).id("s\(r)")
                }
            }
        }.frame(height: 90)
        Button("After").onTap { }.id("after")
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    let mut all: Vec<String> = (0..40).map(|r| format!("s{r}")).collect();
    let there = walk(&mut page, "tab", 60);
    assert_eq!(there[..40], all);
    assert_eq!(there[40..], ["after"]);
    all.reverse();
    page.view.focus(To::Last);
    page.update();
    assert_eq!(walk(&mut page, "shift+tab", 60), all);
}

const PLAIN: &str = r#"component Page(rows: [int] = [], stops: [int] = [0], around: bool = true) {
    state name = ""
    state level = 0.5

    VStack(spacing: 8, alignment: .center) {
        if around { Button("Before").onTap { }.id("before") }
        ScrollView {
            List {
                for r in rows key r {
                    if stops.contains(r) {
                        CONTROL.id("stop\(r)")
                    } else {
                        Text("Row \(r)").frame(height: 40)
                    }
                }
            }
        }.frame(height: 200).id("list")
        if around { Button("After").onTap { }.id("after") }
    }.justify(.center)
}
"#;

fn plain(control: &str, stops: &str, count: i64, at: i64) -> Page {
    let mut page = Page::open(&PLAIN.replace("CONTROL", control), SIZE);
    set(&mut page, "stops", stops);
    page.give_rows("rows", (0..count).collect());
    for _ in 0..4 {
        scroll(&mut page, at as f64 * 40.0);
    }
    let name = format!("stop{at}");
    focus_on(&mut page, &name);
    if control.starts_with("TextField") {
        page.keyboard = page.id(&name);
    }
    page.took();
    page
}

const KEEPS_THE_ARROWS: [&str; 3] = [
    "Slider($level).frame(height: 40)",
    "TextField($name, placeholder: \"Name\").frame(height: 40)",
    "ComboBox(0) { Option(0) { Text(\"A\") } }.onChange { }.frame(height: 40)",
];

#[test]
fn tab_leaves_a_list_whose_other_rows_take_no_focus() {
    for control in KEEPS_THE_ARROWS {
        for (count, at) in [(2, 0), (8, 0), (30, 0), (1000, 0), (1000, 500), (1000, 999)] {
            for (key, end) in [("tab", "after"), ("shift+tab", "before")] {
                let mut page = plain(control, &format!("[{at}]"), count, at);
                assert_eq!(page.key(key), Taken::Used);
                assert_eq!(page.focus(), end, "{key} from {at} of {count}, {control}");
                assert!(shows(&page, &format!("stop{at}")), "the list is where it was");
            }
        }
    }
}

#[test]
fn tab_leaves_a_page_whose_other_rows_take_no_focus() {
    for control in KEEPS_THE_ARROWS {
        for (key, end) in [("tab", Taken::LeavesForward), ("shift+tab", Taken::LeavesBack)] {
            let mut page = plain(control, "[500]", 1000, 500);
            set(&mut page, "around", "false");
            assert_eq!((page.key(key), page.focus().as_str()), (Taken::Used, "stop500"));
            assert!(shows(&page, "stop500"));
            assert_eq!((page.key(key), page.focus().as_str()), (end, ""));
        }
    }
}

#[test]
fn a_held_tab_leaves_a_page_whose_other_rows_take_no_focus() {
    for control in KEEPS_THE_ARROWS {
        for (key, end) in [("tab", Taken::LeavesForward), ("shift+tab", Taken::LeavesBack)] {
            for updates in [1, 2, 3] {
                let mut page = plain(control, "[500]", 1000, 500);
                set(&mut page, "around", "false");
                let mut presses = 1;
                while page.send(key, page.keyboard, true, presses > 1) != end {
                    presses += 1;
                    assert!(presses < 10, "{key}, {updates} updates a press, {control}");
                    for _ in 0..updates {
                        page.step();
                        while let Some(event) = page.view.next_event() {
                            if let Event::Scroll { id, to, .. } = event {
                                page.view.scrolled(id, to, to);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn tab_finds_a_stop_that_came_after_it_found_none() {
    for control in KEEPS_THE_ARROWS {
        let mut page = plain(control, "[500]", 1000, 500);
        set(&mut page, "around", "false");
        page.key("tab");
        assert_eq!(page.focus(), "stop500");
        set(&mut page, "stops", "[500, 503]");
        assert_eq!((page.key("tab"), page.focus().as_str()), (Taken::Used, "stop503"));
    }
}

#[test]
fn tab_leaves_a_list_rather_than_go_past_rows_it_did_not_search() {
    let source = r#"component Page {
    state level = 0.5

    VStack(spacing: 8, alignment: .center) {
        ScrollView {
            List {
                for r in range(400) {
                    if r % 200 == 0 {
                        Slider($level).frame(height: 40).id("\(r)")
                    } else {
                        Text("Row").frame(height: 40)
                    }
                }
                for r in range(400) {
                    if r == 0 {
                        Slider($level).frame(height: 40).id("second")
                    } else {
                        Text("Row").frame(height: 40)
                    }
                }
            }
        }.frame(height: 200).id("list")
        Button("After").onTap { }.id("after")
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    assert!(page.view.drawing().is_some_and(|d| d.entries().len() < 100));
    assert_eq!(walk(&mut page, "tab", 9), ["0", "after"]);
}

#[test]
fn tab_finds_the_stops_in_rows_that_hold_lists() {
    let source = r#"component Page {
    state level = 0.5

    VStack(spacing: 8, alignment: .center) {
        ScrollView {
            List {
                for s in range(5) {
                    VStack(spacing: 8, alignment: .center) {
                        List {
                            for r in range(12) {
                                if (s * 12 + r) % 11 == 0 {
                                    Slider($level).frame(height: 90).id("\(s * 12 + r)")
                                } else {
                                    Text("Row").frame(height: 90)
                                }
                            }
                        }
                    }
                }
            }
        }.frame(height: 200).id("list")
        Button("After").onTap { }.id("after")
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    assert_eq!(walk(&mut page, "tab", 20), ["0", "11", "22", "33", "44", "55", "after"]);
}

#[test]
fn tab_searches_again_when_the_section_it_asked_for_was_not_built() {
    let source = r#"component Page {
    state level = 0.5

    VStack(spacing: 8, alignment: .center) {
        ScrollView {
            List {
                for s in range(58) {
                    VStack(spacing: 8, alignment: .center) {
                        List {
                            for r in range(12) {
                                if s * 12 + r == 663 || s * 12 + r == 676 {
                                    Slider($level).frame(height: 40).id("\(s * 12 + r)")
                                } else {
                                    Text("Row").frame(height: 40)
                                }
                            }
                        }
                    }
                }
            }
        }.frame(height: 200).id("list")
        Button("After").onTap { }.id("after")
    }.justify(.center)
}"#;
    for start in [27040.0, 27120.0] {
        let mut page = Page::open(source, SIZE);
        let list = page.id("list");
        for _ in 0..6 {
            page.view.scrolled(list, start, start);
            page.update();
        }
        focus_on(&mut page, "663");
        assert_eq!((page.key("tab"), page.focus().as_str()), (Taken::Used, "676"), "from {start}");
    }
}

#[test]
fn tab_goes_on_where_the_list_it_searched_was_dropped() {
    let source = r#"component Page {
    state level = 0.5

    VStack(spacing: 8, alignment: .center) {
        ScrollView {
            List {
                for s in range(200) {
                    VStack(spacing: 8, alignment: .center) {
                        Text("Head")
                        List {
                            for r in range(3) {
                                if (s * 3 + r) % 9 == 2 {
                                    Slider($level).frame(height: 40).id("\(s * 3 + r)")
                                } else {
                                    Text("Row").frame(height: 90)
                                }
                            }
                        }
                    }
                }
            }
        }.frame(height: 200).id("list")
        Button("After").onTap { }.id("after")
    }.justify(.center)
}"#;
    for (start, first) in [(8743.0, 101), (10582.0, 119), (11195.0, 128)] {
        let mut page = Page::open(source, SIZE);
        scroll(&mut page, start);
        let c = page.view.corners(page.id("list"), page.now).unwrap();
        for action in [DOWN, UP] {
            let (x, y) = (c[0].0 + 200.0, c[0].1 + 100.0);
            page.view.pointer(&Pointer { action, clicks: 1, x, y, time: page.now, ..Pointer::default() });
        }
        page.update();
        let stops = (0..8).map(|k| (first + 9 * k).to_string());
        assert_eq!(walk(&mut page, "tab", 8), stops.collect::<Vec<_>>(), "from {start}");
    }
}

#[test]
fn tab_leaves_a_list_across_in_a_row_where_it_is() {
    let source = r#"component Page {
    state level = 0.5

    VStack(spacing: 8, alignment: .center) {
        ScrollView {
            List {
                for s in range(3) {
                    if s == 1 {
                        ScrollView(.horizontal) {
                            List(.horizontal) {
                                for r in range(500) {
                                    Text("Picture").frame(width: 60, height: 40)
                                }
                            }
                        }.frame(width: 200, height: 40).id("across")
                    } else {
                        Slider($level).frame(height: 40).id("\(s)")
                    }
                }
            }
        }.frame(height: 200).id("list")
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    page.took();
    assert_eq!(walk(&mut page, "tab", 9), ["0", "2"]);
    assert!(page.took().is_empty(), "nothing scrolls");
}

#[test]
fn tab_finds_the_next_stop_behind_rows_without_one() {
    for control in KEEPS_THE_ARROWS {
        for (key, stops, to) in [("tab", "[500, 515]", 515), ("shift+tab", "[500, 485]", 485)] {
            let mut page = plain(control, stops, 1000, 500);
            assert_eq!(page.key(key), Taken::Used);
            let name = format!("stop{to}");
            assert_eq!((page.focus(), shows(&page, &name)), (name, true), "{key}, {control}");
        }
    }
}

#[test]
fn tab_goes_on_from_a_combo_box_in_a_list_to_the_next_row() {
    let options = "{ Option(0) { Text(\"A\") } Option(1) { Text(\"B\") } }";
    let controls = [("ComboBox(at)", ".onChange { now => at = now }", "box"), ("Segments($at)", "", "tabs")];
    let lists = [
        ("ScrollView { List {", ".frame(height: 90)", "box"),
        ("ScrollView(.horizontal) { List(.horizontal) {", ".frame(width: 90, height: 60)", "tabs"),
    ];
    for (right_to_left, (control, change, name), (list, frame, goes_on)) in
        [false, true].into_iter().flat_map(|r| controls.into_iter().flat_map(move |c| lists.map(|l| (r, c, l))))
    {
        let source = format!(
            r#"component Page {{
    state at = 0

    VStack(spacing: 8, alignment: .center) {{
        {list}
            for r in range(12) {{ {control} {options}{change}.id("row\(r)") }}
        }} }}{frame}
        Button("After").onTap {{ }}.id("after")
    }}.justify(.center)
}}"#
        );
        let mut page = Page::open(&source, SIZE);
        page.view.set_theme(loom_page::look::Theme { right_to_left, ..Default::default() });
        page.update();
        let rows = if name == goes_on { 12 } else { 1 };
        let mut all: Vec<String> = (0..rows).map(|r| format!("row{r}")).collect();
        let there = walk(&mut page, "tab", 20);
        assert_eq!(there[..rows], all, "{name} in {list}");
        assert_eq!(there[rows..], ["after"], "{name} in {list}");
        assert_eq!(page.get("at"), "0", "Tab chooses nothing");
        page.view.focus(To::Last);
        page.update();
        if name == goes_on {
            all.reverse();
            assert_eq!(walk(&mut page, "shift+tab", 20), all, "{name} in {list}");
        }
    }
}

#[test]
fn tab_walks_through_a_row_with_a_combo_box_and_a_button() {
    let source = r#"component Page {
    state at = 0

    VStack(spacing: 8, alignment: .center) {
        ScrollView {
            List {
                for r in range(3) {
                    HStack(spacing: 8) {
                        Button("Before").onTap { }.id("button\(r)")
                        ComboBox(at) {
                            Option(0) { Text("A") }
                            Option(1) { Text("B") }
                        }.onChange { now => at = now }.id("box\(r)")
                    }.justify(.center)
                }
            }
        }.frame(height: 90)
        ScrollView {
            List {
                for r in range(3) {
                    HStack(spacing: 8) {
                        ComboBox(at) {
                            Option(0) { Text("A") }
                            Option(1) { Text("B") }
                        }.onChange { now => at = now }.id("choice\(r)")
                        Button("After").onTap { }.id("press\(r)")
                    }.justify(.center)
                }
            }
        }.frame(height: 90)
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    let there = walk(&mut page, "tab", 20);
    assert_eq!(there, ["button0", "box0", "button1", "box1", "button2", "box2", "choice0", "press0"]);
    focus_on(&mut page, "press0");
    page.key("down");
    assert_eq!(page.focus(), "choice1", "a button leaves the arrows to the list");
    assert_eq!(walk(&mut page, "shift+tab", 2), ["press0", "choice0"]);
}

#[test]
fn arrows_follow_the_screen_from_right_to_left() {
    let source = r#"component Page {
    state level = 0.5
    state tab = 1

    VStack(spacing: 8, alignment: .center) {
        Slider($level).id("slider")
        Segments($tab) {
            Option(0) { Text("A") }
            Option(1) { Text("B") }
            Option(2) { Text("C") }
        }.id("tabs")
        ScrollView(.horizontal) {
            List(.horizontal) {
                Button("D").onTap { }.id("d")
                Button("E").onTap { }.id("e")
                Button("F").onTap { }.id("f")
            }
        }.frame(height: 50)
        Slider($level).direction(.leftToRight).id("kept")
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    page.view.set_theme(loom_page::look::Theme { right_to_left: true, screen_reader: true, ..Default::default() });
    page.update();
    page.key("tab");
    let level = |page: &Page| page.view.slots()[page.view.slot("level").unwrap()].as_double().unwrap();
    page.key("left");
    assert!(level(&page) > 0.5, "left raises a right-to-left slider");
    page.key("right");
    page.key("right");
    assert!(level(&page) < 0.5);
    page.key("tab");
    let mut went = Vec::new();
    for key in ["left", "left", "right", "home", "right", "end"] {
        page.key(key);
        went.push(page.get("tab"));
    }
    assert_eq!(went, ["2", "2", "1", "0", "0", "2"]);
    focus_on(&mut page, "d");
    page.key("left");
    assert_eq!(page.focus(), "e");
    page.key("left");
    assert_eq!(page.focus(), "f");
    page.key("right");
    assert_eq!(page.focus(), "e");
    focus_on(&mut page, "kept");
    let before = level(&page);
    page.key("right");
    assert!(level(&page) > before, "a left-to-right slider keeps its keys");
}

#[test]
fn the_focused_row_of_an_inner_list_stays_after_another_was_left() {
    let source = r#"component Page {
    VStack(spacing: 8, alignment: .center) {
        ScrollView {
            List {
                for s in range(40) {
                    VStack(spacing: 8, alignment: .center) {
                        List {
                            for r in range(5) {
                                Button("Row").onTap { }.frame(height: 40).id("\(s) \(r)")
                            }
                        }
                    }
                }
            }
        }.frame(height: 200).id("list")
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    focus_on(&mut page, "0 1");
    focus_on(&mut page, "1 1");
    scroll(&mut page, 5000.0);
    assert_eq!(page.focus(), "1 1");
}
