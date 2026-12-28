use std::collections::BTreeMap;
use std::fs;

use loom_page::Value;
use loom_page::drawing::{Content, ControlKind, Look};
use loom_page::keys::Taken;
use loom_page::look::Theme;
use loom_page::pointer::{DOWN, LEFT, Pointer, RIGHT, UP};
use loom_page::view::{Act, DISABLED, FOCUSABLE, MENU, ON, PRESS, SELECTED, Spoken, TOGGLE, To, WHOLE};

use crate::page::{Page, root};
use crate::spoken::{Random, random_change, random_page, setting};

const SIZE: (f64, f64) = (400.0, 600.0);

fn entries(page: &Page) -> &[Spoken] {
    page.view.spoken().unwrap().entries()
}

pub fn said(page: &Page, label: &str) -> Spoken {
    entries(page).iter().find(|s| &*s.label == label).unwrap_or_else(|| panic!("no {label}")).clone()
}

pub fn act(page: &mut Page, said: &Spoken, act: Act) {
    page.view.act(said.id, said.part, act);
    page.update();
}

fn look(page: &Page, id: u64) -> &Look {
    let drawing = page.view.drawing().unwrap();
    drawing.look(drawing.entries().iter().find(|e| e.id == id).unwrap())
}

fn is_control(page: &Page, id: u64) -> bool {
    matches!(look(page, id).content, Content::Control(_))
}

fn radio(page: &Page, id: u64) -> Option<bool> {
    match &look(page, id).content {
        Content::Control(c) if c.kind == ControlKind::RadioButton => Some(c.value != 0.0),
        _ => None,
    }
}

fn is_the_app_s(page: &Page, id: u64) -> bool {
    matches!(look(page, id).content, Content::Field(_) | Content::Content { .. })
}

fn middle(page: &mut Page, id: u64) -> (f64, f64) {
    let now = page.now;
    let c = page.view.corners(id, now).unwrap();
    ((c[0].0 + c[2].0) / 2.0, (c[0].1 + c[2].1) / 2.0)
}

fn is_hit(page: &mut Page, target: u64, alone: bool) -> bool {
    let (x, y) = middle(page, target);
    if x < 0.0 || y < 0.0 || x >= SIZE.0 || y >= SIZE.1 {
        return false;
    }
    let now = page.now;
    let hit = page.view.item_at(x, y, now);
    if [-0.5, 0.5].iter().any(|d| page.view.item_at(x + d, y + d, now) != hit) {
        return false;
    }
    let drawing = page.view.drawing().unwrap();
    let all = drawing.entries();
    let Some(mut at) = all.iter().position(|e| e.id == hit) else { return false };
    if alone && hit != target {
        return false;
    }
    while all[at].id != target {
        let takes = |s: &Spoken| s.id == all[at].id && s.part == WHOLE && s.flags & (PRESS | DISABLED) != 0;
        if entries(page).iter().any(takes) || is_control(page, all[at].id) || is_the_app_s(page, all[at].id) {
            return false;
        }
        match all.get(all[at].parent as usize) {
            Some(_) => at = all[at].parent as usize,
            None => return false,
        }
    }
    true
}

fn click(page: &mut Page, id: u64, button: u32) {
    let (x, y) = middle(page, id);
    for action in [DOWN, UP] {
        page.view.pointer(&Pointer { action, button, clicks: 1, x, y, time: page.now, ..Pointer::default() });
    }
    page.update();
}

fn hold(page: &mut Page, id: u64) {
    let (x, y) = middle(page, id);
    let at = |action, time| Pointer { action, clicks: 1, x, y, time, ..Pointer::default() };
    page.now += 1.0;
    page.view.pointer(&at(DOWN, page.now));
    page.update();
    page.now += 1.0;
    page.update();
    page.view.pointer(&at(UP, page.now));
    page.update();
}

pub fn log(page: &Page) -> Vec<String> {
    let slot = page.view.slot("log").unwrap();
    page.view.slots()[slot].as_list().unwrap().iter().map(Value::text).collect()
}

struct Pair {
    usual: Page,
    read: Page,
    has_unsaid: bool,
    ways: BTreeMap<&'static str, usize>,
}

impl Pair {
    fn open(source: &str) -> Pair {
        Pair {
            usual: Page::open(source, SIZE),
            read: Page::open(source, SIZE),
            has_unsaid: ["\"none\"", ", hidden: "].iter().any(|says| source.contains(says)),
            ways: BTreeMap::new(),
        }
    }

    fn both(&mut self, mut does: impl FnMut(&mut Page)) {
        for page in [&mut self.usual, &mut self.read] {
            page.now += 1.0;
            does(page);
            page.update();
        }
    }

    fn compare(&mut self, what: &str) {
        let (usual, read) = (&mut self.usual, &mut self.read);
        assert_eq!(usual.took(), read.took(), "{what}: the calls");
        assert_eq!(usual.moved, read.moved, "{what}: the keyboard");
        let state = |page: &Page| format!("{:?}", page.view.slots());
        assert_eq!(state(usual), state(read), "{what}: the state");
        let focus = |page: &Page| page.view.focused().map(|s| (s.id, s.part));
        assert_eq!(focus(usual), focus(read), "{what}: the focus");
    }

    fn is_alike(&self) -> bool {
        let (usual, read) = (entries(&self.usual), entries(&self.read));
        usual.len() == read.len()
            && usual.iter().zip(read).all(|(a, b)| {
                let mut b = b.clone();
                b.item = a.item;
                *a == b
            })
    }

    fn follow(&mut self) {
        for (slot, value) in self.read.view.slots().to_vec().into_iter().enumerate() {
            self.usual.view.set(slot, value);
        }
        self.usual.update();
        self.usual.took();
        self.read.took();
    }

    fn act(&mut self, at: usize, what: Act, by_click: bool) {
        let said = entries(&self.read)[at].clone();
        println!("ACT {what:?} {said:?}");
        let (id, part) = (said.id, said.part);
        let to = To::Item(id, part);
        let takes_focus = said.flags & FOCUSABLE != 0;
        if what == Act::Show {
            self.both(|_| {});
            self.read.view.act(id, part, what);
            self.read.update();
            if takes_focus {
                self.usual.view.focus(to);
                self.usual.update();
                self.read.view.focus(to);
                self.read.update();
                self.way("focus");
            } else {
                self.usual.view.act(id, part, what);
                self.usual.update();
            }
            assert_eq!(self.usual.took(), self.read.took(), "where it scrolled");
            return;
        }
        self.both(|page| {
            if takes_focus {
                page.view.focus(to);
                page.keyboard = if is_the_app_s(page, id) { id } else { 0 };
            } else {
                page.view.act(id, part, Act::Show);
            }
        });
        self.compare("ready");
        if !self.is_alike() {
            return;
        }
        let before = log(&self.read).len();
        let state = |page: &Page| format!("{:?} {}", page.view.slots(), page.moved.len());
        let had = state(&self.read);
        let radio = radio(&self.usual, id);
        self.read.view.act(id, part, what);
        self.read.update();
        let did = self.read.did() || had != state(&self.read);
        let is_chosen = part != WHOLE && said.flags & SELECTED != 0 || radio == Some(true);
        assert!(did || is_chosen, "{what:?} is offered, and did nothing");
        let last = log(&self.read).get(before..).and_then(|l| l.last().cloned()).unwrap_or_default();
        let has_keyboard = takes_focus && !is_the_app_s(&self.usual, id);
        let is_control = is_control(&self.usual, id);
        let usual = &mut self.usual;
        let way = match what {
            Act::Press if last.starts_with("press ") => None,
            Act::Press if part != WHOLE && is_control => {
                usual.view.changed(id, Value::Int(i64::from(part)), true).unwrap();
                Some("title")
            }
            Act::Press if radio.is_some() && (by_click || !has_keyboard) => {
                usual.view.changed(id, Value::Bool(true), true).unwrap();
                Some("switch")
            }
            Act::Press if said.flags & TOGGLE != 0 && is_control && (by_click || !has_keyboard) => {
                usual.view.changed(id, Value::Bool(said.flags & ON == 0), true).unwrap();
                Some("switch")
            }
            Act::Press if has_keyboard && (!by_click || part != WHOLE || is_control) => {
                assert_eq!(usual.key("return"), Taken::Used, "{last}");
                Some("return")
            }
            Act::Press if part == WHOLE && !is_control && is_hit(usual, id, self.has_unsaid) => {
                click(usual, id, LEFT);
                if last.is_empty() || log(usual).len() > before {
                    Some("click")
                } else {
                    hold(usual, id);
                    self.read.now = usual.now;
                    self.read.update();
                    Some("hold")
                }
            }
            Act::Menu if has_keyboard && !by_click => {
                assert_eq!(usual.key("menu"), Taken::Used);
                Some("menu")
            }
            Act::Menu if is_hit(usual, id, true) => {
                click(usual, id, RIGHT);
                Some("right click")
            }
            Act::Other(n) if last.starts_with("swipe ") => {
                let all: Vec<_> = look(usual, id).swipes().map(|a| a.id.clone()).collect();
                let named = said.actions.len() - all.len();
                usual.view.changed(id, Value::String(all[n as usize - named].clone()), true).unwrap();
                Some("swipe")
            }
            _ => None,
        };
        let way = way.unwrap_or_else(|| {
            self.follow();
            "alone"
        });
        self.usual.update();
        self.way(way);
        self.compare(way);
    }

    fn way(&mut self, name: &'static str) {
        *self.ways.entry(name).or_default() += 1;
    }
}

fn offers(said: &Spoken) -> Vec<Act> {
    let mut out = vec![Act::Show];
    out.extend((said.flags & PRESS != 0).then_some(Act::Press));
    out.extend((said.flags & MENU != 0).then_some(Act::Menu));
    out.extend((0..said.actions.len() as u32).map(Act::Other));
    out
}

#[test]
fn a_reader_s_actions_do_what_a_key_or_a_click_does() {
    let mut ways = BTreeMap::new();
    for file in fs::read_dir(root().join("tests/access/pages")).unwrap() {
        let path = file.unwrap().path();
        if path.ends_with("links.loom") {
            continue;
        }
        println!("{}", path.display());
        let source = fs::read_to_string(path).unwrap().replace(", role: \"knob\"", "");
        let page = Page::open(&source, SIZE);
        let all: Vec<_> = entries(&page).iter().map(offers).enumerate().collect();
        for (at, what) in all.into_iter().flat_map(|(at, acts)| acts.into_iter().map(move |a| (at, a))) {
            for by_click in [false, true] {
                let mut pair = Pair::open(&source);
                pair.act(at, what, by_click);
                for (way, n) in pair.ways {
                    *ways.entry(way).or_insert(0) += n;
                }
            }
        }
    }
    println!("{ways:?}");
}

#[test]
fn on_random_pages_too() {
    let mut random = Random(setting("LOOM_ACT_SEED", 0x9E37_79B9_7F4A_7C15));
    let mut ways = BTreeMap::new();
    let mut strayed = 0;
    for _ in 0..setting("LOOM_ACT_ROUNDS", 200) {
        let mut pair = Pair::open(&random_page(&mut random));
        for _ in 0..30 {
            if !pair.is_alike() {
                strayed += 1;
                break;
            }
            let count = entries(&pair.read).len();
            if random.below(4) == 0 || count == 0 {
                let (name, value) = random_change(&mut random);
                println!("SET {name} {value:?}");
                pair.both(|page| {
                    let slot = page.view.slot(name).unwrap();
                    page.view.set(slot, value.clone());
                });
                pair.compare("set");
                continue;
            }
            let at = random.below(count);
            let mut offered = offers(&entries(&pair.read)[at]);
            if random.below(8) != 0 {
                offered.remove(0);
            }
            if offered.is_empty() {
                continue;
            }
            let what = offered[random.below(offered.len())];
            pair.act(at, what, random.below(2) == 0);
            if what == Act::Show {
                break;
            }
        }
        for (way, n) in pair.ways {
            *ways.entry(way).or_insert(0) += n;
        }
    }
    println!("{ways:?}, {strayed} strayed");
    for way in ["click", "focus", "hold", "menu", "return", "right click", "swipe", "switch", "title"] {
        assert!(ways.contains_key(way), "no {way}");
    }
}

#[test]
fn a_reader_reaches_the_end_of_a_long_list() {
    let source = r#"component Page(rows: [int] = []) {
    VStack(spacing: 8, alignment: .center) {
        Text("Chats")
        ScrollView {
            List {
                for r in rows {
                    Text("Row \(r)").frame(height: 20 + r % 7 * 10).onTap { }
                }
            }
        }
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    page.give_rows("rows", (0..1000).collect());
    let last = |page: &Page| entries(page).iter().rfind(|s| s.places > 0).unwrap().clone();
    let mut was = last(&page);
    let mut steps = 0;
    while was.place < was.places {
        act(&mut page, &was, Act::Show);
        let now = last(&page);
        assert!(now.place > was.place, "stuck at {}", was.place);
        assert!(entries(&page).iter().any(|s| s.place == was.place), "the row it went to is still there");
        was = now;
        steps += 1;
    }
    assert_eq!((was.place, &*was.label), (1000, "Row 999"));
    assert!(steps < 200, "{steps} steps");
    while entries(&page).iter().find(|s| s.places > 0).unwrap().place > 1 {
        let first = entries(&page).iter().find(|s| s.places > 0).unwrap().clone();
        act(&mut page, &first, Act::Show);
        assert!(entries(&page).iter().find(|s| s.places > 0).unwrap().place < first.place, "stuck at {}", first.place);
    }
}

#[test]
fn named_actions_keep_their_index_and_swipes_come_after() {
    let source = r#"component Page {
    state log: [string] = []

    Text("Chat")
        .onAccessibilityAction(["Up", "", "Down"]) { i => log.append("named \(i)") }
        .onReveal { action => log.append(action) }
        .reveal(
            leading: [RevealAction(id: "read", title: "Read")],
            trailing: [RevealAction(id: "mute", title: "Mute")]
        )
}"#;
    let mut page = Page::open(source, SIZE);
    let chat = said(&page, "Chat");
    let names: Vec<&str> = chat.actions.iter().map(|a| &**a).collect();
    assert_eq!(names, ["Up", "Down", "Read", "Mute"]);
    for index in [1, 0, 3, 2, 4, u32::MAX] {
        act(&mut page, &chat, Act::Other(index));
    }
    assert_eq!(log(&page), ["named 2", "named 0", "mute", "read"]);
}

#[test]
fn on_accessibility_action_takes_the_names_of_its_actions() {
    let source = r#"component Page {
    state log: [string] = []

    Text("Chat").onAccessibilityAction(["Up", "Down"]) { i => log.append("named \(i)") }
}"#;
    let mut page = Page::open(source, SIZE);
    let chat = said(&page, "Chat");
    let names: Vec<&str> = chat.actions.iter().map(|a| &**a).collect();
    assert_eq!(names, ["Up", "Down"]);
    act(&mut page, &chat, Act::Other(1));
    assert_eq!(log(&page), ["named 1"]);
}

#[test]
fn a_press_of_a_reader_s_own_takes_the_tap_s_place() {
    let source = r#"component Page {
    state log: [string] = []
    state on = false

    VStack(spacing: 8, alignment: .center) {
        Button("One").onTap { log.append("tap") }.onAccessibilityPress { log.append("press") }
        Toggle($on)
            .accessibility("Two")
            .onChange { now => log.append("\(now)") }
            .onAccessibilityPress { log.append("press two") }
        HStack(spacing: 8) { Text("Three") }.onAccessibilityPress { log.append("press three") }
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    for name in ["One", "Two", "Three"] {
        let said = said(&page, name);
        assert_ne!(said.flags & PRESS, 0);
        act(&mut page, &said, Act::Press);
    }
    assert_eq!(log(&page), ["press", "true", "press two", "press three"]);
    assert_eq!(page.get("on"), "true");
    let one = said(&page, "One");
    page.view.focus(To::Item(one.id, WHOLE));
    page.key("space");
    assert_eq!(log(&page).last().unwrap(), "tap");
}

#[test]
fn what_is_not_offered_or_is_gone_is_ignored() {
    let source = r#"component Page(shown: bool = true) {
    state log: [string] = []

    VStack(spacing: 8, alignment: .center) {
        Text("Plain")
        Text {
            Span("See ")
            Span("this").link("a.b")
        }
        Button("Off").onTap { log.append("off") }.onMenu { log.append("menu") }.disabled(!shown)
        if shown { Button("Pin").onTap { log.append("pin") } }
    }.justify(.center)
}"#;
    let mut page = Page::open(source, SIZE);
    let all = [Act::Press, Act::Menu, Act::Show, Act::Other(0)];
    let (pin, off) = (said(&page, "Pin"), said(&page, "Off"));
    for (id, part) in [(said(&page, "Plain").id, WHOLE), (said(&page, "See this").id, WHOLE), (pin.id, 0), (999, WHOLE)]
    {
        for a in all {
            page.view.act(id, part, a);
        }
    }
    let slot = page.view.slot("shown").unwrap();
    page.view.set(slot, Value::Bool(false));
    page.update();
    for s in [&pin, &off] {
        for a in all {
            act(&mut page, s, a);
        }
    }
    page.view.set_theme(Theme::default());
    page.update();
    act(&mut page, &off, Act::Press);
    assert_eq!((log(&page), page.took()), (Vec::new(), Vec::new()));
}
