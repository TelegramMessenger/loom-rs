use std::collections::HashMap;

use loom_page::Value;
use loom_page::keys;
use loom_page::look::Theme;
use loom_page::view::{
    ADDED, CHILDREN, DISABLED, FOCUSABLE, HAS_VALUE, MENU, MIXED, NAME, ON, PRESS, Role, SELECTED, STATE, Spoken,
    TOGGLE, VALUE, View, WHOLE,
};

use crate::page::Page;

type Key = (u64, u32);

#[derive(Default)]
pub struct Mirror {
    had: HashMap<Key, Spoken>,
    inside: HashMap<Option<Key>, Vec<Key>>,
}

fn key(s: &Spoken) -> Key {
    (s.id, s.part)
}

fn directly_inside(list: &[Spoken], from: usize, to: usize) -> Vec<Key> {
    let mut out = Vec::new();
    let mut k = from;
    while k < to {
        out.push(key(&list[k]));
        k = list[k].end as usize;
    }
    out
}

impl Mirror {
    pub fn follow(&mut self, view: &mut View) {
        let anew = view.spoken_from_nothing();
        let Some(speech) = view.spoken() else {
            assert!(self.had.is_empty());
            return;
        };
        let list = speech.entries();
        for (at, (kept, new)) in list.iter().zip(&anew).enumerate() {
            assert_eq!(kept, new, "{at} isn't as one made from nothing");
        }
        assert_eq!(list.len(), anew.len());
        for gone in speech.gone() {
            assert!(self.had.remove(gone).is_some(), "{gone:?} is gone, and wasn't there");
            self.inside.remove(&Some(*gone));
        }
        let mut last = None;
        for change in speech.changes() {
            assert!(last < Some(change.index), "in order, each once");
            last = Some(change.index);
            assert_ne!(change.what, 0);
            let Some(new) = list.get(change.index as usize) else {
                assert_eq!((change.index, change.what), (u32::MAX, CHILDREN));
                self.inside.insert(None, directly_inside(list, 0, list.len()));
                continue;
            };
            let inside = directly_inside(list, change.index as usize + 1, new.end as usize);
            if change.what == ADDED {
                assert!(self.had.insert(key(new), new.clone()).is_none(), "{new:?} was there");
                self.inside.insert(Some(key(new)), inside);
                continue;
            }
            let old = self.had.get_mut(&key(new)).unwrap_or_else(|| panic!("{new:?} changed, and wasn't there"));
            assert_eq!(change.what & NAME != 0, (&old.label, &old.help) != (&new.label, &new.help));
            let numbers = |s: &Spoken| (s.value_text.clone(), s.value, s.min, s.max, s.step, s.flags & HAS_VALUE);
            assert_eq!(change.what & VALUE != 0, numbers(old) != numbers(new));
            let state = |s: &Spoken| (s.role, s.flags, s.actions.clone());
            assert_eq!(change.what & STATE != 0, state(old) != state(new));
            assert_eq!(change.flags, old.flags ^ new.flags);
            *old = new.clone();
            let before = self.inside.insert(Some(key(new)), inside.clone()).unwrap();
            assert_eq!(change.what & CHILDREN != 0, before != inside);
        }
        assert_eq!(self.had.len(), list.len());
        for (at, new) in list.iter().enumerate() {
            let old = &self.had[&key(new)];
            let unplaced = |s: &Spoken| {
                let mut s = s.clone();
                (s.parent, s.end, s.place, s.places) = (0, 0, 0, 0);
                s
            };
            assert_eq!(unplaced(old), unplaced(new), "changed without a word");
            let end = new.end as usize;
            assert!(at < end && end <= list.len());
            let around = list.get(new.parent as usize);
            assert!(around.is_none_or(|p| (new.parent as usize) < at && end <= p.end as usize));
            assert_eq!(self.inside[&Some(key(new))], directly_inside(list, at + 1, end));
            let inside = directly_inside(list, at + 1, end);
            assert!(inside.iter().all(|k| list.iter().any(|s| key(s) == *k && s.parent == at as u32)));
            assert!(new.place <= new.places);
        }
        let top = directly_inside(list, 0, list.len());
        assert_eq!(self.inside.get(&None).cloned().unwrap_or_default(), top);
        let stops = if list.is_empty() { Vec::new() } else { view.stops() };
        for stop in stops {
            let said = list.iter().find(|s| s.id == stop.id && s.part == stop.part);
            assert!(said.is_some_and(|s| s.flags & FOCUSABLE != 0), "{stop:?} can have focus, and can't be said");
        }
        if let Some(spot) = view.focused() {
            let said = list.iter().find(|s| s.id == spot.id && s.part == spot.part);
            assert!(
                said.is_some_and(|s| s.flags & (FOCUSABLE | DISABLED) != 0),
                "{spot:?} has focus, and can't be said"
            );
        }
    }
}

fn number(n: f64) -> String {
    format!("{}", (n * 1e6).round() / 1e6)
}

pub fn lines(view: &View) -> Vec<String> {
    let list = view.spoken().map_or(&[][..], |s| s.entries());
    let mut out = Vec::new();
    let mut ends: Vec<u32> = Vec::new();
    for (at, s) in list.iter().enumerate() {
        while ends.last().is_some_and(|&e| at as u32 >= e) {
            ends.pop();
        }
        let role = match s.role {
            Role::Group => "Group",
            Role::Text => "StaticText",
            Role::Heading => "Heading",
            Role::Image => "Image",
            Role::Link => "Link",
            Role::Button => "Button",
            Role::CheckBox => "CheckBox",
            Role::RadioButton => "RadioButton",
            Role::Switch => "Switch",
            Role::Slider => "Slider",
            Role::Progress => "ProgressIndicator",
            Role::Tab => "Tab",
            Role::List => "List",
            Role::Row => "Row",
            Role::Field => "TextField",
            Role::Content => "Content",
            Role::ComboBox => "ComboBox",
        };
        let mut line = format!("{}AX{role}", "  ".repeat(ends.len()));
        if !s.label.is_empty() {
            line += &format!(" {:?}", s.label);
        }
        if s.flags & TOGGLE != 0 {
            line += if s.flags & MIXED != 0 {
                " value 2"
            } else if s.flags & ON != 0 {
                " value 1"
            } else {
                " value 0"
            };
        }
        if !s.value_text.is_empty() {
            line += &format!(" value {:?}", s.value_text);
        } else if s.flags & HAS_VALUE != 0 {
            line += &format!(" value {}", number(s.value));
        } else if s.role == Role::Text {
            line += &format!(" value {:?}", s.label);
        }
        if !s.help.is_empty() {
            line += &format!(" help {:?}", s.help);
        }
        if s.flags & DISABLED != 0 {
            line += " disabled";
        }
        if s.flags & SELECTED != 0 {
            line += " selected";
        }
        if s.places > 0 {
            line += &format!(" {} of {}", s.place, s.places);
        }
        let mut does: Vec<String> = Vec::new();
        for (flag, name) in [(PRESS, "press"), (MENU, "menu")] {
            if s.flags & flag != 0 {
                does.push(name.into());
            }
        }
        does.extend(s.actions.iter().map(|a| format!("{a:?}")));
        if !does.is_empty() {
            line += &format!(" [{}]", does.join(", "));
        }
        out.push(line);
        ends.push(s.end);
    }
    out
}

fn say(source: &str) -> String {
    lines(&Page::open(source, (400.0, 600.0)).view).join("\n")
}

#[track_caller]
pub fn says(source: &str, expected: &str) {
    let expected: Vec<&str> = expected.trim_matches('\n').lines().collect();
    let cut = expected[0].len() - expected[0].trim_start().len();
    let expected: Vec<&str> = expected.iter().map(|l| &l[cut.min(l.len())..]).collect();
    assert_eq!(say(source), expected.join("\n").trim_end());
}

#[test]
fn a_label_and_help_on_a_list_are_the_list_s() {
    says(
        r#"component Page {
    ScrollView {
        List {
            for i in range(2) {
                Text("Row \(i)")
            }
        }.accessibility("Chats", hint: "All of them")
    }
}"#,
        r#"
        AXList "Chats" help "All of them"
          AXRow "Row 0" 1 of 2
          AXRow "Row 1" 2 of 2
        "#,
    );
}

#[test]
fn a_row_says_its_words_once_and_what_is_in_it_is_a_child() {
    says(
        r#"extern image star

component Page(tab: int = 1) {
    state on = true

    List {
        for i in range(1) {
            HStack(spacing: 8) {
                Text("Ada")
                Text {
                    Span("see ")
                    Span("this").link("a.b")
                }
                Image(.star).accessibility("Favorite")
                Toggle($on)
                Progress(0.5).accessibility("Sent")
                Button("Call").onTap { }
            }.justify(.center).onTap { on = false }
        }
    }
}"#,
        r#"
        AXList
          AXRow "Ada" value 1 value "see this, Favorite" 1 of 1 [press]
            AXLink "this" [press]
            AXProgressIndicator "Sent" value 0.5
            AXButton "Call" [press]
        "#,
    );
}

#[test]
fn headers_are_headings_and_rows_count_through_every_loop() {
    says(
        r#"component Page {
    List {
        Text("Before")
        for i in range(2) {
            VStack(spacing: 8, alignment: .center) {
                if i == 0 {
                    Text("Pinned").sticky()
                } else {
                    Text("Row \(i)")
                }
            }
        }
        for i in range(2) {
            Text("More \(i)")
        }
    }
}"#,
        r#"
        AXList
          AXStaticText "Before" value "Before"
          AXRow "Pinned" 1 of 4
          AXRow "Row 1" 2 of 4
          AXRow "More 0" 3 of 4
          AXRow "More 1" 4 of 4
        "#,
    );
    says(
        r#"component Page {
    List {
        for i in range(3) {
            if i == 1 {
                Text("Friends").sticky()
            } else {
                Text("Row \(i)")
            }
        }
    }
}"#,
        r#"
        AXList
          AXRow "Row 0" 1 of 1
          AXHeading "Friends"
          AXRow "Row 2" 1 of 1
        "#,
    );
}

#[test]
fn links_are_children_and_a_text_that_is_one_link_is_that_link() {
    let source = r#"component Page {
    VStack(spacing: 8, alignment: .center) {
        Text {
            Span("Read the ")
            Span("ter").link("a.b")
            Span("ms").link("a.b")
            Span(" and ")
            Span("rules").link("c.d")
        }
        Text {
            Span("  ")
            Span("Only").link("a.b")
            Span(" this").link("a.b")
        }
        Text {
            Span("Tap or ")
            Span("go").link("a.b")
        }.onTap { }
    }.justify(.center)
}"#;
    says(
        source,
        r#"
        AXStaticText "Read the terms and rules" value "Read the terms and rules"
          AXLink "terms" [press]
          AXLink "rules" [press]
        AXLink "Only this" [press]
        AXButton "Tap or go" [press]
          AXLink "go" [press]
        "#,
    );
    let page = Page::open(source, (400.0, 600.0));
    let parts: Vec<u32> = page.view.spoken().unwrap().entries().iter().map(|s| s.part).collect();
    assert_eq!(parts, [WHOLE, 1, 4, 1, WHOLE, 1]);
}

#[test]
fn a_span_whose_link_is_empty_is_said_as_text() {
    says(
        r#"component Page {
    let parts = [Span(text: "Read the ", link: ""), Span(text: "rules", link: "a.b")]
    let none = [Span(text: "Nothing", link: "")]

    VStack(spacing: 8, alignment: .center) {
        Text(spans: parts)
        Text(spans: none)
        Text {
            Span("Plain").link("")
            Span(" too")
        }
    }.justify(.center)
}"#,
        r#"
        AXStaticText "Read the rules" value "Read the rules"
          AXLink "rules" [press]
        AXStaticText "Nothing" value "Nothing"
        AXStaticText "Plain too" value "Plain too"
        "#,
    );
}

#[test]
fn icons_are_left_out_of_a_label_and_its_value() {
    let source = format!(
        r#"component Page {{
    VStack(spacing: 8, alignment: .center) {{
        HStack(spacing: 8) {{ Text("{icon}") Text("Private Chats") Text("3 exceptions") Text("{chevron}") }}.onTap {{ }}
        HStack(spacing: 8) {{ Text("Sounds") Text("{icon} {chevron}") }}.onTap {{ }}
    }}
}}"#,
        icon = '\u{E713}',
        chevron = '\u{E76C}',
    );
    says(
        &source,
        r#"
        AXButton "Private Chats" value "3 exceptions" [press]
        AXButton "Sounds" [press]
        "#,
    );
}

#[test]
fn words_values_and_states_follow_swift() {
    says(
        r#"extern image star

component Page {
    VStack(spacing: 8, alignment: .center) {
        HStack(spacing: 8) {
            Text(" Language ")
            Text("English")
            Text("›")
        }.onTap { }
        Button("Next →").onTap { }
        Button("›").onTap { }
        HStack(spacing: 8) {
            Text("Alerts")
            Text("on")
            Text("loud")
        }.onTap { }.accessibility(role: .checkBox, selected: true)
        HStack(spacing: 8) { Text("Alerts") }
            .onTap { }
            .accessibility(role: .checkBox, value: "mixed")
        HStack(spacing: 8) {
            Text("A")
            Rectangle().accessibility("Chosen", role: .radioButton, selected: true)
        }.onTap { }
        Button("Plain").onTap { }.accessibility("Said", value: "this", hint: "why", selected: true)
        Text("Left").accessibility("Battery", role: .text, value: "Left")
        VStack(spacing: 8, alignment: .center) { Text("Not a button") }
            .accessibility("Nobody says this")
        Image(.star)
        Text("")
        Text("Hidden").hidden()
    }.justify(.center)
}"#,
        r#"
        AXButton "Language" value "English" [press]
        AXButton "Next" [press]
        AXButton "›" [press]
        AXCheckBox "Alerts, on, loud" value 1 [press]
        AXCheckBox "Alerts, mixed" value 1 [press]
        AXRadioButton "A, Chosen" selected [press]
        AXButton "Said" value "this" help "why" selected [press]
        AXStaticText "Battery" value "Left"
        AXStaticText "Not a button" value "Not a button"
        "#,
    );
}

#[test]
fn check_boxes_and_radio_buttons_say_what_they_are() {
    says(
        r#"component Page {
    state on = true

    VStack(spacing: 8, alignment: .center) {
        CheckBox($on).accessibility("Own")
        RadioButton($on, true).accessibility("One")
        HStack(spacing: 8) {
            CheckBox(on)
            Text("Sounds")
        }.onTap { }
        HStack(spacing: 8) {
            RadioButton(!on, true)
            Text("Banners")
        }.onTap { }
    }.justify(.center)
}"#,
        r#"
        AXCheckBox "Own" value 1 [press]
        AXRadioButton "One" selected 1 of 2 [press]
        AXCheckBox "Sounds" value 1 [press]
        AXRadioButton "Banners" 2 of 2 [press]
        "#,
    );
}

#[test]
fn a_mixed_check_box_says_it_is_mixed() {
    says(
        r#"component Page(on: bool = false) {
    VStack(spacing: 8, alignment: .center) {
        CheckBox(on, mixed: true).onChange { }.accessibility("All")
        HStack(spacing: 8) {
            CheckBox(on, mixed: true)
            Text("Stickers")
        }.onTap { }
        HStack(spacing: 8) {
            CheckBox(!on, mixed: false)
            Text("Emoji")
        }.onTap { }
    }.justify(.center)
}"#,
        r#"
        AXCheckBox "All" value 2 [press]
        AXCheckBox "Stickers" value 2 [press]
        AXCheckBox "Emoji" value 1 [press]
        "#,
    );
}

#[test]
fn swipes_come_after_the_named_actions() {
    let source = |disabled: bool| {
        format!(
            r#"component Page {{
    Text("Chat")
        .onTap {{ }}
        .onAccessibilityAction(["Up", "Down"]) {{ }}
        .reveal(
            leading: [RevealAction(id: "read", title: "Read")],
            trailing: [RevealAction(id: "mute", title: "Mute")]
        )
        .onReveal {{ }}
        .disabled({disabled})
}}"#
        )
    };
    says(&source(false), r#"AXButton "Chat" [press, "Up", "Down", "Read", "Mute"]"#);
    says(&source(true), r#"AXButton "Chat" disabled"#);
}

#[test]
fn a_combo_box_says_its_chosen_title_and_opens_on_a_press() {
    says(
        r#"component Page {
    state ttl = 1

    VStack(spacing: 8, alignment: .center) {
        ComboBox(ttl) {
            Option(0) { Text("Month") }
            Option(1) { Text("Year") }
        }.onChange { now => ttl = now }.accessibility("Away for")
        ComboBox(0) { Option(0) { Text("Off") } }.onChange { }.disabled()
    }.justify(.center)
}"#,
        r#"
        AXComboBox "Away for" value "Year" [press]
        AXComboBox value "Off" disabled
        "#,
    );
}

#[test]
fn a_tab_group_has_tabs_and_scrolls_that_fit_say_nothing() {
    says(
        r#"component Page {
    state tab = 1

    VStack(spacing: 8, alignment: .center) {
        VStack(spacing: 8, alignment: .center) {
            Segments($tab) {
                Option(0) { Text("One") }
                Option(1) { Text("Two") }
            }
            Text("Page")
        }.accessibility("Pages", role: .tabs)
        Segments($tab) { Option(0) { Text("Off") } }.disabled()
        ScrollView { Text("Fits") }.frame(height: 100)
        ScrollView {
            Text("Long")
            Rectangle().frame(height: 900)
        }.frame(height: 100).accessibility("Terms")
    }.justify(.center)
}"#,
        r#"
        AXGroup "Pages"
          AXGroup value "Two"
            AXTab "One" [press]
            AXTab "Two" selected [press]
          AXStaticText "Page" value "Page"
        AXGroup disabled
          AXRadioButton "Off" disabled
        AXStaticText "Fits" value "Fits"
        AXGroup "Terms"
          AXStaticText "Long" value "Long"
        "#,
    );
}

fn changes(page: &mut Page, set: &[(&str, Value)]) -> Vec<(String, u32, u32)> {
    for (name, value) in set {
        let slot = page.view.slot(name).unwrap();
        page.view.set(slot, value.clone());
    }
    page.step();
    let speech = page.view.spoken().unwrap();
    let name = |index: u32| speech.entries().get(index as usize).map_or(String::new(), |s| s.label.to_string());
    let out = speech.changes().iter().map(|c| (name(c.index), c.what, c.flags)).collect();
    page.update();
    out
}

#[test]
fn a_change_says_what_differs_and_which_flags() {
    let mut page = Page::open(
        r#"component Page(name: string = "Ada", shown: bool = true, count: number = 0) {
    state on = false
    state level = 0.5

    VStack(spacing: 8, alignment: .center) {
        HStack(spacing: 8) {
            Text(name)
            Text("\(count) new")
        }.onTap { }.accessibility(selected: on)
        Slider($level).accessibility("Volume")
        Toggle($on).accessibility("Sounds")
        if shown { Button("Gone").onTap { } }
        Rectangle().frame(width: 10, height: count)
    }.justify(.center)
}"#,
        (400.0, 600.0),
    );
    let one = |name: &str, what, flags| vec![(name.to_owned(), what, flags)];
    assert_eq!(changes(&mut page, &[("name", Value::string("Bob"))]), one("Bob", NAME, 0));
    assert_eq!(changes(&mut page, &[("count", Value::Int(2))]), one("Bob", VALUE, 0));
    assert_eq!(changes(&mut page, &[("level", Value::Double(0.7))]), one("Volume", VALUE, 0));
    let both = vec![("Bob".into(), STATE, SELECTED), ("Sounds".into(), STATE, ON)];
    assert_eq!(changes(&mut page, &[("on", Value::Bool(true))]), both);
    assert_eq!(changes(&mut page, &[("shown", Value::Bool(false))]), one("", CHILDREN, 0));
    let back = vec![("Gone".into(), ADDED, 0), (String::new(), CHILDREN, 0)];
    assert_eq!(changes(&mut page, &[("shown", Value::Bool(true))]), back);
    assert_eq!(changes(&mut page, &[("shown", Value::Bool(true))]), []);
}

#[test]
fn rows_that_only_moved_are_not_changes() {
    let mut page = Page::open(
        r#"component Page(rows: [int] = []) {
    List {
        for r, i in rows key i {
            Text("Row \(r)").onTap { }
        }
    }
}"#,
        (400.0, 600.0),
    );
    page.give_rows("rows", (0..50).collect());
    page.edit_rows(1, 0, &[100]);
    page.step();
    let speech = page.view.spoken().unwrap();
    let rows: Vec<(&str, u64, u64)> = speech.entries()[1..5].iter().map(|s| (&*s.label, s.place, s.places)).collect();
    assert_eq!(rows, [("Row 0", 1, 51), ("Row 100", 2, 51), ("Row 1", 3, 51), ("Row 2", 4, 51)]);
    let changes: Vec<(u32, u32)> = speech.changes().iter().map(|c| (c.index, c.what)).collect();
    assert_eq!(changes, [(0, CHILDREN), (2, ADDED)]);
    page.update();
}

#[test]
fn a_pager_says_its_page_until_it_leaves_and_again_when_it_comes_back() {
    let pager = r#"Pager($at) { Text("a") Text("b") Text("c") }.frame(width: 300, height: 100)"#;
    let other = r#"if on { Text("x") }"#;
    let leaving = [
        format!("{other} else {{ {pager} }}"),
        format!("{other} else {{ VStack(spacing: 8, alignment: .center) {{ {pager} }} }}"),
        format!("{other}\nVStack(spacing: 8, alignment: .center) {{ {pager} }}.hidden(on)"),
    ];
    for leaves in leaving {
        let source = format!(
            r#"component Page(on: bool = false) {{
    state at = 0

    VStack(spacing: 8, alignment: .center) {{
        {leaves}
        Text("end")
    }}.justify(.center).contentAnimation(.easeOut(0.3))
}}"#
        );
        let mut page = Page::open(&source, (300.0, 500.0));
        let steps = [
            ("at", Value::Int(1), "b"),
            ("on", Value::Bool(true), "x"),
            ("at", Value::Int(2), "x"),
            ("on", Value::Bool(false), "c"),
            ("at", Value::Int(1), "b"),
        ];
        for (name, value, said) in steps {
            page.now += 0.05;
            changes(&mut page, &[(name, value)]);
            let labels: Vec<&str> = page.view.spoken().unwrap().entries().iter().map(|s| &*s.label).collect();
            assert_eq!(labels, [said, "end"], "{leaves}");
        }
    }
}

#[test]
fn turning_the_reader_off_takes_everything_away() {
    let mut page = Page::open(
        r#"component Page {
    Button("One").onTap { }
}"#,
        (400.0, 600.0),
    );
    page.view.set_theme(Theme::default());
    page.step();
    let speech = page.view.spoken().unwrap();
    assert_eq!((speech.entries().len(), speech.gone().len()), (0, 1));
    page.step();
    assert!(page.view.spoken().is_none());
    page.view.set_theme(Theme { screen_reader: true, ..Theme::default() });
    page.step();
    assert_eq!(lines(&page.view), [r#"AXButton "One" [press]"#]);
}

pub struct Random(pub u64);

impl Random {
    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

pub fn says_about(random: &mut Random, n: usize) -> String {
    let s = random.below(4);
    match random.below(22) {
        0 => format!(r#".accessibility("Says \(s{s})")"#),
        1 => format!(r#".accessibility(role: s{s} == 1 ? .button : .group)"#),
        2 => format!(r#".accessibility(role: .checkBox, selected: s{s} == 1)"#),
        3 => format!(r#".accessibility(role: .radioButton, selected: s{s} == 1)"#),
        4 => format!(r#".accessibility(value: "v\(s{s})", hint: s{s} == 1 ? "help" : "")"#),
        5 => format!(r#".accessibility("", role: .heading, hidden: s{s} == 0)"#),
        6 => r#".accessibility("", role: .tabs)"#.into(),
        7 => r#".accessibility("Tabs", role: .tabs)"#.into(),
        8 => {
            let names = format!(r#"(s{s} == 1 ? ["a", "", "b"] : ["c"])"#);
            format!(r#".onAccessibilityAction{names} {{ i => log.append("named {n} \({names}[i])") }}"#)
        }
        9 => format!(r#".onMenu {{ e => log.append("menu {n} \(e.x) \(e.y)") }}"#),
        10 => format!(r#".onLongPress {{ log.append("hold {n}") }}"#),
        11 => format!(r#".onTap {{ e => log.append("tap {n} \(e.x) \(e.y)") }}"#),
        16 => format!(r#".onTap {{ log.append("tap {n}"); s{s} = (s{s} + 1) % 3 }}"#),
        17 => format!(r#".onAccessibilityPress {{ log.append("press {n}") }}"#),
        18 => {
            let action = |id: &str, title: &str| format!(r#"[RevealAction(id: "{id}{n}", title: "{title}")]"#);
            let (leading, trailing) = (action("l", "L"), action("t", "T"));
            format!(
                r#".reveal(leading: {leading}, trailing: {trailing}).onReveal {{ action => log.append("swipe {n} \(action)") }}"#
            )
        }
        19 => ".focusable(false)".into(),
        20 => format!(".focusable(s{s} == 1)"),
        14 => format!(r#".accessibility(role: s{s} == 1 ? .tabs : .button)"#),
        15 => format!(r#".accessibility(role: s{s} == 1 ? .tabs : .group)"#),
        12 => format!(".disabled(s{s} == 1)"),
        13 => format!(".hidden(s{s} == 1)"),
        _ => String::new(),
    }
}

fn says_about_a_control(control: &str, random: &mut Random, n: usize) -> String {
    let says = says_about(random, n).replace(" \\(e.x) \\(e.y)", "");
    match says.split_once(", selected:") {
        Some((role, _)) if !says.contains(".radioButton") || control.contains("$on") => format!("{role})"),
        _ if control.starts_with("TextField") && says.starts_with(".onTap") => String::new(),
        _ => says,
    }
}

pub const HEAD: &str = "component Page {
state log: [string] = []
state name = \"\"
state on = false
state level = 0.5
state titles = [\"x\", \"y\"]
state rows = [1, 2, 3]
state s0 = 0
state s1 = 0
state s2 = 0
state s3 = 0
func move(key: int, before: int?) {
    let end = before == nil ? rows.count() : rows.findIndex(r => r == before)
    rows.move(from: rows.findIndex(r => r == key), before: end)
}
";

pub type Stack = [&'static str; 2];

pub const COLUMN: Stack = ["VStack(spacing: 8, alignment: .center) {", "}.justify(.center)"];
pub const ROW: Stack = ["HStack(spacing: 8) {", "}.justify(.center)"];
pub const TITLES: &str = "{ for title, i in titles key i { Option(i) { Text(title) } } }";

const NEVER: &str = "if s0 == 9 { Text(\"never\") }";

pub fn items(random: &mut Random, depth: usize, row: Stack, out: &mut String) {
    for _ in 0..1 + random.below(3) {
        let n = out.len();
        let s = random.below(4);
        let (open, close) = match random.below(if depth == 0 { 9 } else { 16 }) {
            0 => (format!(r#"Button("b\(s{s})")"#), "button"),
            1 | 2 => (format!(r#"Text(s{s} == 2 ? "" : "t\(s{s})")"#), ""),
            3 => {
                (format!(r#"Text {{ Span("a") Span("b").link("c") Span("\(s{s})").link(s{s} == 0 ? "c" : "e") }}"#), "")
            }
            4 => (["Toggle($on)", "CheckBox($on)", "RadioButton($on, true)"][n % 3].into(), "control"),
            5 => (format!("Slider($level, step: s{s} * 0.1)"), "control"),
            6 if n.is_multiple_of(2) => (format!("Segments($s0) {TITLES}"), "control"),
            6 => (format!("ComboBox(s0) {TITLES}.onChange {{ now => s0 = now }}"), "control"),
            7 => ("Image(.star)".into(), ""),
            8 => (format!(r#"TextField($name, placeholder: "Field \(s{s})")"#), "control"),
            9 => (format!("if s{s} != 1 {{"), "}"),
            10 => (format!("for r in range(s{s} + 1) {{"), "}"),
            11 => (format!("ScrollView {{ Rectangle().frame(height: s{s} * 100)"), "}.frame(height: 150)"),
            12 => ("ScrollView { List { for r in rows {".into(), "list"),
            _ => {
                let [open, close] = [row, COLUMN][random.below(2)];
                (open.into(), close)
            }
        };
        out.push_str(&open);
        if !["", "button", "control"].contains(&close) {
            out.push('\n');
            items(random, depth - 1, row, out);
        }
        match close {
            "}" if open.starts_with("for") => *out += &format!("{NEVER} }}"),
            "}" => out.push('}'),
            "list" => {
                *out += &format!(
                    "{NEVER} }} }}{} }}.frame(height: 150){}",
                    says_about(random, n),
                    says_about(random, n + 1)
                )
            }
            "control" => *out += &says_about_a_control(&open, random, n),
            "button" => {
                let says = says_about(random, n);
                if !says.starts_with(".onTap") {
                    *out += &format!(r#".onTap {{ log.append("button {n}") }}"#);
                }
                *out += &says;
            }
            _ => *out += &format!("{close}{}", says_about(random, n)),
        }
        out.push('\n');
    }
}

pub fn setting(name: &str, default: u64) -> u64 {
    std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(default)
}

pub fn random_page(random: &mut Random) -> String {
    let mut body = String::new();
    items(random, 3, ROW, &mut body);
    let [open, close] = COLUMN;
    let source = format!("extern image star\n{HEAD}{open}\n{body}{close}\n}}\n");
    println!("PAGE\n{source}");
    source
}

pub fn random_change(random: &mut Random) -> (&'static str, Value) {
    match random.below(11) {
        0 => ("on", Value::Bool(random.below(2) == 0)),
        1 => ("level", Value::Double(random.below(4) as f64 / 4.0)),
        2 => ("name", Value::string(["", "Ada"][random.below(2)])),
        3 => ("titles", Value::list((0..random.below(4)).map(|i| Value::string(&i.to_string())).collect())),
        4 | 5 => {
            let mut rows: Vec<i64> = (0..random.below(30) as i64).collect();
            let from = random.below(8).min(rows.len());
            rows.rotate_left(from);
            ("rows", Value::list(rows.into_iter().map(Value::Int).collect()))
        }
        _ => (["s0", "s1", "s2", "s3"][random.below(4)], Value::Int(random.below(3) as i64)),
    }
}

#[test]
fn random_pages_say_every_change() {
    let mut random = Random(setting("LOOM_SPOKEN_SEED", 0x2545_F491_4F6C_DD1D));
    let rounds = setting("LOOM_SPOKEN_ROUNDS", 300) as usize;
    let (mut said, mut changed) = (0, 0);
    for _ in 0..rounds {
        let source = random_page(&mut random);
        let mut page = Page::open(&source, (400.0, 600.0));
        for _ in 0..25 {
            if random.below(12) == 0 {
                let name = ["tab", "down", "space", "end"][random.below(4)];
                println!("KEY {name}");
                page.view
                    .key(&keys::Key { name, modifiers: 0, field: 0, down: true, repeats: false, sends: false })
                    .unwrap();
                page.update();
                continue;
            }
            let (name, value) = random_change(&mut random);
            let slot = page.view.slot(name).unwrap();
            println!("SET {name} {value:?}");
            page.view.set(slot, value);
            page.step();
            let speech = page.view.spoken().unwrap();
            changed += speech.changes().len();
            said += speech.entries().len();
            page.update();
        }
    }
    assert!(said > 100 * rounds && changed > 10 * rounds, "{said} said, {changed} changed");
}
