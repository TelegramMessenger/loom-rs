use std::collections::{BTreeMap, BTreeSet};

use loom_page::drawing::{Content, ControlKind, Entry, IS_DISABLED, Kind, SCROLL_ACROSS, SCROLL_PAGES, TAKES_FOCUS};
use loom_page::items::NO_ITEM;
use loom_page::keys::Taken;
use loom_page::look::Theme;
use loom_page::pointer::{
    CANCEL, DOWN, FOCUSES, LEAVE, MOVE, PHASE_BEGAN, PHASE_CHANGED, Pointer, RIGHT, TOUCH, UP, WHEEL,
};
use loom_page::view::{Act, FOCUSABLE, Role, SELECTED, Spoken, Spot, To, WHOLE};
use loom_page::{NodeKind, PropKey};

use crate::page::Page;
use crate::spoken::{Random, items, random_change, says_about, setting};

const SIZE: (f64, f64) = (400.0, 600.0);
const KEYS: [&str; 24] = [
    "tab",
    "tab",
    "shift+tab",
    "down",
    "down",
    "up",
    "left",
    "right",
    "home",
    "end",
    "pageDown",
    "pageUp",
    "space",
    "return",
    "menu",
    "escape",
    "cmd+k",
    "delete",
    "option+shift+down",
    "option+shift+down",
    "option+shift+up",
    "option+shift+up",
    "option+shift+left",
    "option+shift+right",
];

const BESIDE: [&str; 4] = [
    "",
    "if r == s3 { Button(\"beside\") { log.append(\"beside \\(r)\") } }\n",
    "for k in (r == s3 ? [2, 1] : [1, 2]) key k { Rect().frame(width: 9, height: 9).accessibilityLabel(k == s2 ? \"\" : \"part\") }\n",
    "Text(\"beside \\(r)\")\n",
];

fn section(random: &mut Random, out: &mut String) {
    let n = out.len();
    let (open, close) = match random.below(16) {
        0 => ("ScrollView { List { for r in rows key r { HStack {".into(), "} } } }.frame(height: 200)"),
        1 => (
            "ScrollView { List { for r in rows key r { if r % 5 == 0 { Text(\"head\").sticky() }\nVStack {".into(),
            "} } } }.frame(height: 200)",
        ),
        2 => (
            "ScrollView { LazyGrid(columns: 3, spacing: 2) { for r in rows key r { VStack {".into(),
            "}.onTap { log.append(\"tap cell \\(r)\") } } } }.frame(height: 200)",
        ),
        3 => (
            "ScrollView(.horizontal) { List(.horizontal) { for r in rows key r { VStack {".into(),
            "}.onTap { log.append(\"tap across \\(r)\") } } } }.frame(width: 200, height: 100)",
        ),
        4 => ("Pager(selection: $s1) { Button(\"page\") {}".into(), "}.frame(width: 300, height: 150)"),
        5 => ("ViewThatFits { HStack {".into(), "}\nText(\"short\").onTap { log.append(\"tap short\") } }"),
        6 => (format!("if s{} != 1 {{ VStack {{", random.below(4)), "}.animation(.spring) }"),
        7 => (
            format!("Button(\"go\") {{ ui.focus(\"place{}\") }}.id(\"place{}\")\nVStack {{", random.below(6), n % 6),
            "}.onFocus { log.append(\"focused \\(focused)\") }",
        ),
        8 => (
            format!("ScrollView {{ List {{ for r in rows key r {{ {}HStack {{", BESIDE[random.below(4)]),
            "}.moveDisabled(r == s1) }.onMove { rows.move(from: from, to: to) } } }.frame(height: 200)",
        ),
        9 => (
            format!("VStack {{ for r in rows key r {{ {}if r != s2 {{ VStack {{", BESIDE[random.below(4)]),
            "} } }.onMove { log.append(\"moves \\(from) \\(to)\"); rows.move(from: from, to: to) } }",
        ),
        10 => (
            "ScrollView(.horizontal) { List(.horizontal) { for r in rows key r { VStack {".into(),
            "} }.onMove { rows.move(from: from, to: to) } } }.frame(width: 200, height: 100)",
        ),
        11 => (
            "VStack { for r in slice(rows, 0, 9) key r { HStack { RadioButton(value: s1 == r % 3); Text(\"R\") }.onTap { s1 = r % 3 }.disabled(s2 == r % 4) }".into(),
            "}",
        ),
        12 => (
            "HStack { for r in slice(rows, 0, 9) key r { if r % 7 != s3 { Text(\"R\").onTap { s1 = r % 3 }.accessibility(role: \"radioButton\", value: s1 == r % 3) } }".into(),
            "}",
        ),
        13 => (
            "VStack { VStack { for r in slice(rows, 0, 9) key r { HStack { RadioButton(value: s1 == r % 3); Text(\"R\") }.onTap { s1 = r % 3 } }.onMove { rows.move(from: from, to: to) } }".into(),
            "}",
        ),
        _ => ("VStack {".into(), "}"),
    };
    out.push_str(&open);
    out.push('\n');
    items(random, 2, out);
    out.push_str(close);
    if !close.ends_with(") }") && !close.ends_with("\\(focused)\") }") {
        out.push_str(&says_about(random, n));
    }
    out.push('\n');
}

fn wide_page(random: &mut Random) -> String {
    let mut body = String::new();
    for _ in 0..1 + random.below(3) {
        section(random, &mut body);
    }
    let metas = ["", "meta structuralAnimation = 0.2\n", "meta takesTab = true\n"];
    let handlers = [
        "",
        "on key(name, modifiers) { if s0 != 1 { ui.pass() } else { log.append(\"key \" + name) } }\n",
        "on key(name) { if name == \"k\" { withAnimation(0.3) { s0 = (s0 + 1) % 3 } } else { ui.pass() } }\non keyUp(name) { log.append(\"up \" + name) }\non fieldKey(name, id, send, modifiers) { log.append(\"field \" + name); if s1 != 1 { ui.pass() } }\n",
    ];
    let (open, close) = [("ScrollView { VStack {", "} }"), ("VStack {", "}")][random.below(2)];
    let source = format!(
        "import ui\n{}state log = []\nstate name = \"\"\nstate on = false\nstate level = 0.5\nstate titles = [\"x\", \"y\"]\nstate rows = [1, 2, 3]\nstate s0 = 0\nstate s1 = 0\nstate s2 = 0\nstate s3 = 0\n{open}\n{body}{close}\n{}",
        metas[random.below(3)],
        handlers[random.below(3)],
    );
    println!("PAGE\n{source}");
    source
}

fn ends(page: &Page, item: u32) -> (f64, f64) {
    let extent = page.view.layout().unwrap().extent(item).unwrap();
    (extent.min, extent.max.max(extent.min))
}

fn keep_inside(page: &mut Page) {
    for _ in 0..8 {
        let drawing = page.view.drawing().unwrap();
        let scrolls = drawing.entries().iter().filter(|e| !drawing.leaving(e) && drawing.look(e).kind == Kind::Scroll);
        let beyond = scrolls.copied().find_map(|e| {
            let layout = page.view.layout().unwrap();
            let (at, rest) = (layout.position(e.item)?, layout.target(e.item)?);
            let (from, most) = ends(page, e.item);
            let to = rest.clamp(from, most);
            ((to - at).abs() > 0.5 || (to - rest).abs() > 0.5).then_some((e.id, to))
        });
        let Some((id, to)) = beyond else { return };
        page.view.scrolled(id, to, to);
        page.update();
    }
}

struct Fuzzed {
    page: Page,
    quiet: Option<Page>,
    row_stops: usize,
}

impl Fuzzed {
    fn both<T: PartialEq + std::fmt::Debug>(&mut self, mut does: impl FnMut(&mut Page) -> T) -> T {
        let out = does(&mut self.page);
        if let Some(quiet) = &mut self.quiet {
            assert_eq!(does(quiet), out, "without a screen reader");
        }
        out
    }

    fn step(&mut self, random: &mut Random) {
        match random.below(16) {
            0..=4 => {
                let key = KEYS[random.below(KEYS.len())];
                let (down, repeats) = (random.below(8) != 0, random.below(6) == 0);
                println!("KEY {key} down {down} repeats {repeats}");
                self.both(|page| {
                    let taken = page.send(key, page.keyboard, down, repeats);
                    if matches!(taken, Taken::LeavesForward | Taken::LeavesBack) {
                        page.keyboard = 0;
                    }
                    taken
                });
            }
            5 | 6 => {
                let (x, y) = (random.below(400) as f64, random.below(600) as f64);
                let button = if random.below(5) == 0 { RIGHT } else { 0 };
                let kind = if random.below(5) == 0 { TOUCH } else { 0 };
                let last = if random.below(6) == 0 { CANCEL } else { UP };
                let gives = random.below(4) != 0;
                println!("CLICK {x} {y} button {button} kind {kind} last {last} gives {gives}");
                self.both(|page| {
                    let time = page.now;
                    let p = Pointer { kind, button, clicks: 1, x, y, time, ..Pointer::default() };
                    let flags = page.view.pointer(&Pointer { action: DOWN, ..p }).flags;
                    let took = if gives { press_focuses(page, flags) } else { 0 };
                    let pressed = page.view.focused();
                    let then = page.view.pointer(&Pointer { action: last, ..p }).flags;
                    assert_eq!(page.view.focused(), pressed);
                    let asks = [flags, then].map(|f| f & FOCUSES != 0);
                    assert!(!asks[usize::from(kind != TOUCH)], "a finger asks on its tap, the mouse on its press");
                    assert!(last == UP || !asks[1], "it went on to scroll");
                    let tapped = if gives { press_focuses(page, then) } else { 0 };
                    (flags, took, then, tapped)
                });
            }
            7 => {
                let (x, y) = (random.below(400) as f64, random.below(600) as f64);
                let action = [MOVE, DOWN, UP, LEAVE][random.below(4)];
                println!("POINTER {action} {x} {y}");
                self.both(|page| {
                    page.view.pointer(&Pointer { action, clicks: 1, x, y, time: page.now, ..Pointer::default() }).flags
                });
            }
            8 | 9 => {
                let (x, y) = (random.below(400) as f64, random.below(600) as f64);
                let by = random.below(600) as f64 - 300.0;
                let phase = [PHASE_BEGAN, PHASE_CHANGED][random.below(2)];
                println!("WHEEL {x} {y} by {by}");
                self.both(|page| {
                    let time = page.now;
                    let p = Pointer { action: WHEEL, x, y, dy: by, phase, time, ..Pointer::default() };
                    page.view.pointer(&p).flags
                });
            }
            10 | 11 => {
                let (at, to) = (random.below(8), random.below(1500) as f64);
                println!("SCROLL {at} {to}");
                self.both(|page| {
                    let drawing = page.view.drawing().unwrap();
                    let is_there = |e: &&Entry| !drawing.leaving(e) && drawing.look(e).kind == Kind::Scroll;
                    let scrolls = drawing.entries().iter().filter(is_there);
                    let Some(scroll) = scrolls.copied().nth(at) else { return };
                    let (from, most) = ends(page, scroll.item);
                    let mut to = to.clamp(from, most);
                    let drawing = page.view.drawing().unwrap();
                    if matches!(&drawing.look(&scroll).content, Content::Scroll(s) if s.flags & SCROLL_PAGES != 0) {
                        let width = page.view.layout().unwrap().frame(scroll.item).width.max(1.0);
                        to = (to / width).round() * width;
                    }
                    page.view.scrolled(scroll.id, to, to);
                });
            }
            12 => {
                let (at, part) = (random.below(40), [WHOLE, WHOLE, 1][random.below(3)]);
                println!("FOCUS {at} {part}");
                self.both(|page| {
                    let entry = page.view.drawing().unwrap().entries().get(at).copied();
                    let to = entry.map_or(To::Nothing, |e| To::Item(e.id, part));
                    let took = page.view.focus(to);
                    if took != 0 || to == To::Nothing {
                        page.keyboard = page.takes_keyboard(took);
                    }
                    took
                });
            }
            13 if self.quiet.is_none() => {
                let all = self.page.view.spoken().unwrap().entries();
                if all.is_empty() {
                    return;
                }
                let said = &all[random.below(all.len())];
                let act = [Act::Press, Act::Menu, Act::Show, Act::Other(random.below(3) as u32)][random.below(4)];
                println!("ACT {act:?} {said:?}");
                let (id, part) = (said.id, said.part);
                self.page.view.act(id, part, act);
            }
            13 => {
                let size = (200.0 + random.below(300) as f64, 300.0 + random.below(400) as f64);
                println!("SIZE {size:?}");
                self.both(|page| page.view.resize(size.0, size.1, 1.0));
            }
            _ => {
                let (name, value) = random_change(random);
                println!("SET {name} {value:?}");
                self.both(|page| {
                    let slot = page.view.slot(name).unwrap();
                    page.view.set(slot, value.clone());
                });
            }
        }
    }

    fn let_go(&mut self) {
        if self.page.view.items().dragged().is_some() {
            println!("LET GO");
            self.both(|page| {
                page.view.pointer(&Pointer { action: CANCEL, time: page.now, ..Pointer::default() }).flags
            });
            self.settle(5.0);
            self.settle(5.0);
        }
    }

    fn settle(&mut self, by: f64) {
        self.both(|page| {
            page.now += by;
            page.update();
            keep_inside(page);
            let state = format!("{:?}", page.view.slots());
            let focus = page.view.focused().map(|at| (at.id, at.part));
            (page.took(), page.keyboard, focus, state)
        });
        check(&self.page);
        self.row_stops += check_rows(&self.page);
    }
}

fn press_focuses(page: &mut Page, flags: u32) -> u64 {
    let (was, stops) = (page.view.focused(), page.view.stops());
    let was_the_app_s = was.is_some_and(|s| page.takes_keyboard(s.id) != 0);
    let took = page.give_keyboard(flags);
    let now = page.view.focused();
    if flags & FOCUSES == 0 {
        assert_eq!((took, now), (0, was), "the press leaves the keyboard alone");
    } else if took != 0 {
        assert_eq!(now.map(|s| s.id), Some(took));
        let spot = now.unwrap();
        assert!(stops.contains(&spot) || is_in_a_list(page, spot) || is_a_radio(page, spot), "{spot:?} isn't a stop");
    } else {
        assert!(now == was || was_the_app_s && now.is_none(), "{was:?} became {now:?}");
    }
    took
}

fn is_in_a_list(page: &Page, spot: Spot) -> bool {
    let items = page.view.items();
    let mut at = spot.item;
    while at != NO_ITEM {
        if matches!(page.view.document().nodes[items.node(at) as usize].kind, NodeKind::List | NodeKind::Hlist) {
            return true;
        }
        at = items.parent(at);
    }
    false
}

fn is_a_radio(page: &Page, spot: Spot) -> bool {
    let (drawing, items, document) = (page.view.drawing().unwrap(), page.view.items(), page.view.document());
    let at = drawing.position(spot.item, spot.id).unwrap() as usize;
    let end = drawing.entries()[at].end as usize;
    let takes_focus = drawing.look_of(spot.item).unwrap().flags & TAKES_FOCUS != 0;
    takes_focus
        && drawing.entries()[at..end].iter().any(|e| {
            let role = items.value_of(document, e.item, PropKey::AccessibilityRole);
            document.nodes[items.node(e.item) as usize].kind == NodeKind::RadioButton
                || role.is_some_and(|r| r.as_str() == Some("radioButton"))
        })
}

fn check_groups(page: &Page, stops: &[Spot]) {
    let (said, drawing) = (page.view.spoken().map_or(&[][..], |s| s.entries()), page.view.drawing().unwrap());
    let entries = drawing.entries();
    let radios: Vec<(u32, &Spoken)> = said
        .iter()
        .filter(|s| s.role == Role::RadioButton && s.part == WHOLE && s.places > 0)
        .filter(|s| !is_in_a_list(page, Spot { item: s.item, id: s.id, part: WHOLE }))
        .map(|s| (drawing.position(s.item, s.id).unwrap(), s))
        .collect();
    let mut groups: BTreeMap<u32, Vec<&Spoken>> = BTreeMap::new();
    for &(e, said) in &radios {
        let mut at = entries[e as usize].parent;
        while !radios.iter().any(|r| r.0 != e && (at..entries[at as usize].end).contains(&r.0)) {
            at = entries[at as usize].parent;
        }
        groups.entry(at).or_default().push(said);
    }
    for members in groups.values() {
        let places: Vec<u64> = members.iter().map(|s| s.place).collect();
        assert_eq!(places, (1..=members[0].places).collect::<Vec<_>>(), "{members:?}");
        let takers = || members.iter().filter(|s| s.flags & FOCUSABLE != 0);
        let tabbed = || takers().filter(|s| !tab_passes(page, s.item));
        let on = tabbed().find(|s| s.flags & SELECTED != 0);
        let chosen = takers().find(|s| s.flags & SELECTED != 0);
        let enters = on.or(tabbed().next()).or(chosen).or(takers().next()).map(|s| s.id);
        let is_stop = |s: &&&Spoken| stops.iter().any(|at| at.part == WHOLE && at.id == s.id);
        let found: Vec<u64> = takers().filter(is_stop).map(|s| s.id).collect();
        assert_eq!(found.len(), usize::from(enters.is_some()), "one stop in {members:?}");
        let says_a_text = |s: &&Spoken| {
            let value = page.view.items().value_of(page.view.document(), s.item, PropKey::AccessibilityValue);
            value.is_some_and(|v| v.as_str().is_some())
        };
        if !members.iter().any(says_a_text) {
            assert_eq!(found.first().copied(), enters, "Tab enters at the one that is on in {members:?}");
        }
    }
}

fn tab_passes(page: &Page, item: u32) -> bool {
    let value = page.view.items().value_of(page.view.document(), item, PropKey::Focusable);
    value.is_some_and(|v| !v.is_truthy())
}

fn check(page: &Page) {
    let drawing = page.view.drawing().unwrap();
    assert!(drawing.entries().iter().all(|e| drawing.look_of(e.item).is_some()), "an item has no look");
    let stops = page.view.stops();
    check_groups(page, &stops);
    let Some(at) = page.view.focused() else {
        assert_eq!(page.keyboard, 0, "a field has the keyboard, and nothing has focus");
        return;
    };
    let drawing = page.view.drawing().unwrap();
    assert!(drawing.entries().iter().any(|e| e.id == at.id && !drawing.leaving(e)), "{at:?} is gone");
    let off = drawing.look_of(at.item).is_some_and(|l| l.flags & IS_DISABLED != 0);
    assert!(off || stops.contains(&at) || is_a_radio(page, at), "{at:?} isn't a stop");
    assert!(page.keyboard == 0 || page.keyboard == at.id, "{} has the keyboard, and {at:?} focus", page.keyboard);
    page.focus();
}

fn entries_hold(entries: &[Entry], e: &Entry, inside: &[&Entry]) -> bool {
    entries.get(e.parent as usize).is_some_and(|p| inside.iter().any(|i| i.id == p.id))
}

fn check_rows(page: &Page) -> usize {
    let (drawing, items, document) = (page.view.drawing().unwrap(), page.view.items(), page.view.document());
    let mut rows: BTreeMap<u32, Vec<&Entry>> = BTreeMap::new();
    for e in drawing.entries().iter().filter(|e| !drawing.leaving(e)) {
        let mut at = e.item;
        while at != NO_ITEM {
            let list = items.parent(at);
            if items.is_row(at) && document.nodes[items.node(list) as usize].prop(PropKey::OnMove).is_some() {
                rows.entry(at).or_default().push(e);
            }
            at = list;
        }
    }
    let mut found = 0;
    for (row, inside) in rows {
        let own: Vec<&&Entry> = inside.iter().filter(|e| drawing.is_row_stop(e.item)).collect();
        let takes = |e: &&&Entry| drawing.look(e).flags & TAKES_FOCUS != 0;
        let is_top = |e: &Entry| !entries_hold(drawing.entries(), e, &inside);
        let counts = |e: &&&Entry| takes(e) && !tab_passes(page, e.item);
        let takes_itself = |e: &&Entry| takes(&e) && !drawing.is_row_stop(e.item);
        let others = inside.iter().filter(counts).count() - own.iter().copied().filter(counts).count();
        let entries = drawing.entries();
        let tops: Vec<&Entry> = inside.iter().copied().filter(|e| is_top(e)).collect();
        let disabled =
            |e: &&Entry| items.value_of(document, e.item, PropKey::MoveDisabled).is_some_and(|v| v.is_truthy());
        let is_free = others == 0 && !tops.iter().any(disabled);
        let heard: Vec<&Entry> =
            tops.into_iter().filter(|e| is_free && !drawing.is_quiet(e.item) && !takes_itself(e)).collect();
        let says = |e: &Entry| {
            let at = drawing.position(e.item, e.id).unwrap() as usize;
            entries[at..e.end as usize].iter().any(|e| drawing.has_words(e.item))
        };
        let expected = heard.iter().min_by_key(|e| (tab_passes(page, e.item), !says(e)));
        assert_eq!(own.iter().map(|e| e.id).collect::<Vec<_>>(), Vec::from_iter(expected.map(|e| e.id)), "row {row}");
        found += own.len();
    }
    found
}

fn place_of(page: &Page, spot: Spot) -> String {
    let items = page.view.items();
    let mut place = spot.part.to_string();
    let mut at = spot.item;
    while at != NO_ITEM {
        place += &format!(" {}", items.node(at));
        if items.is_row(at) {
            place += &format!("[{:?}]", items.key(at));
        }
        at = items.parent(at);
    }
    place
}

fn around(page: &mut Page) -> bool {
    let mut ways = Vec::new();
    let mut walks_rows = false;
    for (name, end, start) in [("tab", Taken::LeavesForward, To::First), ("shift+tab", Taken::LeavesBack, To::Last)] {
        let mut seen: Vec<Spot> = Vec::new();
        let mut places = BTreeSet::new();
        page.view.focus(To::Nothing);
        page.keyboard = 0;
        let most = 1000;
        if page.view.focus(start) != 0 {
            page.update();
            loop {
                let at = page.view.focused().unwrap();
                let place = place_of(page, at);
                assert!(places.insert(place.clone()), "{name} came back to {at:?} {place}");
                if seen.len() == most {
                    return false;
                }
                is_on_screen(page, at);
                walks_rows |= keeps_the_arrows(page, at);
                seen.push(at);
                if page.key(name) == end {
                    break;
                }
            }
        }
        ways.push(seen);
    }
    if walks_rows {
        return true;
    }
    ways[1].reverse();
    assert_eq!(ways[0], ways[1], "Tab and Shift-Tab");
    let mut stops = page.view.stops();
    stops.retain(|s| !tab_passes(page, s.item));
    assert_eq!(ways[0], stops, "Tab and the stops");
    true
}

fn keeps_the_arrows(page: &Page, spot: Spot) -> bool {
    let (drawing, items) = (page.view.drawing().unwrap(), page.view.items());
    let mut lists = Vec::new();
    let mut at = items.parent(spot.item);
    while at != NO_ITEM {
        let kind = page.view.document().nodes[items.node(at) as usize].kind;
        if !items.is_row(at) && matches!(kind, NodeKind::List | NodeKind::Hlist) {
            lists.push(kind == NodeKind::List && !page.view.layout().unwrap().is_grid(at));
        }
        at = items.parent(at);
    }
    match &drawing.look_of(spot.item).unwrap().content {
        Content::Field(_) => !lists.is_empty(),
        Content::Control(c) if matches!(c.kind, ControlKind::Slider | ControlKind::ComboBox) => !lists.is_empty(),
        Content::Control(_) => lists.len() > 1 || lists.contains(&false),
        _ => lists.len() > 1,
    }
}

fn is_past_the_end(page: &Page, scroll: u64, from: f64) -> bool {
    let item = page.view.drawing().unwrap().entries().iter().find(|e| e.id == scroll).unwrap().item;
    let layout = page.view.layout().unwrap();
    let rest = ends(page, item).1 - layout.target(item).unwrap();
    rest < 1.0 && from > 0.0
}

fn is_on_screen(page: &mut Page, at: Spot) {
    let drawing = page.view.drawing().unwrap();
    let entries = drawing.entries();
    let mut e = entries.iter().position(|e| e.id == at.id).unwrap() as u32;
    let mut scrolls = Vec::new();
    while let Some(entry) = entries.get(e as usize) {
        if let Content::Scroll(s) = &drawing.look(entry).content
            && entry.id != at.id
        {
            scrolls.push((entry.id, s.flags & SCROLL_ACROSS != 0, s.flags & SCROLL_PAGES != 0));
        }
        e = entry.parent;
    }
    let now = page.now;
    let place = |page: &mut Page, id| {
        let c = page.view.corners(id, now).unwrap();
        (c[0].0, c[0].1, c[2].0, c[2].1)
    };
    let own = place(page, at.id);
    for (scroll, across, pages) in scrolls {
        let all = place(page, scroll);
        let side = |c: (f64, f64, f64, f64), across| if across { (c.0, c.2) } else { (c.1, c.3) };
        let shows = |across| {
            let ((from, to), (start, end)) = (side(own, across), side(all, across));
            from < end && to > start || to - from < 1.0 || end - start < 1.0
        };
        let cut_off = pages || is_past_the_end(page, scroll, side(own, across).0 - side(all, across).0);
        assert!(shows(across) || cut_off, "{at:?} at {own:?} doesn't show in {all:?}");
        if !shows(across) || !shows(!across) {
            break;
        }
    }
}

fn turn(page: &mut Page, screen_reader: bool) {
    page.view.set_theme(loom_page::look::Theme { right_to_left: true, screen_reader, ..Default::default() });
    page.update();
}

#[test]
fn random_pages_hold_under_any_input() {
    let mut random = Random(setting("LOOM_FUZZED_SEED", 0xD1B5_4A32_D192_ED03));
    let (rounds, mut row_stops) = (setting("LOOM_FUZZED_ROUNDS", 150) as usize, 0);
    let (mut walks, mut cut) = (0, 0);
    for round in 0..rounds {
        let source = wide_page(&mut random);
        let quiet = (random.below(2) == 0).then(|| Page::open_quiet(&source, SIZE).find_links());
        let mut fuzzed = Fuzzed { page: Page::open(&source, SIZE).find_links(), quiet, row_stops: 0 };
        if round % 2 == 1 {
            turn(&mut fuzzed.page, true);
            if let Some(quiet) = &mut fuzzed.quiet {
                turn(quiet, false);
            }
        }
        for _ in 0..40 {
            for _ in 0..1 + random.below(3) / 2 * random.below(4) {
                fuzzed.step(&mut random);
            }
            fuzzed.settle([0.0, 0.016, 0.1, 1.0][random.below(4)]);
        }
        fuzzed.settle(5.0);
        fuzzed.settle(5.0);
        if !source.contains("takesTab") && !source.contains("on key") {
            fuzzed.let_go();
            println!("AROUND");
            walks += 1;
            cut += usize::from(!around(&mut fuzzed.page));
        }
        row_stops += fuzzed.row_stops;
    }
    println!("{cut} of {walks} walks were too long to finish");
    assert!(cut * 10 <= walks || rounds < 100, "{cut} of {walks} walks were too long to finish");
    assert!(row_stops > rounds || rounds < 100, "{row_stops} rows took the focus themselves");
}

const SLIDER: &str = "Slider(value: $level)";
const FIELD: &str = "TextField(\"Name\", text: $name)";
const COMBO_BOX: &str = "ComboBox(titles: titles, selected: at).onChange { at = newValue }";
const SEGMENTS: &str = "Segments(titles: titles, binding: $at)";

#[test]
fn tab_gets_through_random_long_lists_where_few_rows_take_focus() {
    let mut random = Random(setting("LOOM_FUZZED_SEED", 0x5851_F42D_4C95_7F2D));
    let (mut found, mut left) = (0, 0);
    for _ in 0..setting("LOOM_FUZZED_ROUNDS", 150) {
        let most = [10, 100, 1000][random.below(3)];
        let count = 2 + random.below(most);
        let apart = [3, 15, 60, 400][random.below(4)];
        let start = random.below(count);
        let mut stops: BTreeSet<usize> = (0..count / apart).map(|_| random.below(count)).collect();
        stops.insert(start);
        let named: Vec<usize> = stops.iter().copied().collect();
        let form = random.below(5);
        let control = match form {
            1 => [SLIDER, FIELD, SEGMENTS][random.below(3)],
            2 => [SLIDER, FIELD, COMBO_BOX, SEGMENTS][random.below(4)],
            _ => [SLIDER, FIELD, COMBO_BOX][random.below(3)],
        };
        let cell = |row: &str| {
            format!(
                "if {named:?}.contains({row}) {{ {control}.frame(width: 90, height: 40).id(\"\\({row})\") }} else {{ Text(\"row\").frame(width: 90, height: 40) }}"
            )
        };
        let half = count / 2;
        let list = match form {
            0 => format!("ScrollView {{ List {{ for r in range({count}) key r {{ {} }} }} }}", cell("r")),
            1 => format!(
                "ScrollView(.horizontal) {{ List(.horizontal) {{ for r in range({count}) key r {{ {} }} }} }}",
                cell("r")
            ),
            2 => format!(
                "ScrollView {{ LazyGrid(columns: 3, spacing: 0) {{ for r in range({count}) key r {{ {} }} }} }}",
                cell("r")
            ),
            3 => format!(
                "ScrollView {{ List {{ for r in range({half}) key r {{ {} }}\nText(\"between\")\nfor r in range({}) key r {{ {} }} }} }}",
                cell("r"),
                count - half,
                cell(&format!("(r + {half})")),
            ),
            _ => format!(
                "ScrollView {{ List {{ for s in range({}) key s {{ VStack {{ List {{ for r in range(12) key r {{ {} }} }} }} }} }} }}",
                count.div_ceil(12),
                cell("(s * 12 + r)"),
            ),
        };
        let around = random.below(2) == 0;
        let button = |name: &str| if around { format!("Button(\"b\") {{}}.id(\"{name}\")") } else { String::new() };
        let source = format!(
            "state level = 0.5\nstate name = \"\"\nstate at = 0\nstate titles = [\"x\", \"y\"]\nVStack {{\n{}\n{list}.frame(width: 300, height: 200).id(\"list\")\n{}\n}}",
            button("before"),
            button("after"),
        );
        let forward = random.below(2) == 0;
        let right_to_left = random.below(2) == 0;
        println!("LONG from {start} forward {forward} right to left {right_to_left}\n{source}");
        let mut page = Page::open_quiet(&source, SIZE);
        page.view.set_theme(Theme { right_to_left, ..Theme::default() });
        page.update();
        let list = page.id("list");
        let spot = |page: &Page, name: &str| {
            let drawing = page.view.drawing().unwrap();
            drawing.entries().iter().find(|e| &*drawing.look(e).name == name).map(|e| e.id)
        };
        for _ in 0..6 {
            let at = match form {
                1 if right_to_left => start as f64 * -90.0,
                1 => start as f64 * 90.0,
                2 => (start / 3) as f64 * 40.0,
                _ => start as f64 * 40.0,
            };
            page.view.scrolled(list, at, at);
            page.update();
        }
        let item = page.view.drawing().unwrap().entries().iter().find(|e| e.id == list).unwrap().item;
        let rests = page.view.layout().unwrap().target(item).unwrap();
        page.view.scrolled(list, rests, rests);
        page.update();
        let built = |r: &&usize| spot(&page, &r.to_string()).is_some();
        let Some(&start) = stops.iter().filter(built).min_by_key(|r| r.abs_diff(start)) else { continue };
        let id = spot(&page, &start.to_string()).unwrap();
        assert_ne!(page.view.focus(To::Item(id, WHOLE)), 0);
        page.keyboard = page.takes_keyboard(id);
        page.update();
        let (key, end, leaves) =
            if forward { ("tab", "after", Taken::LeavesForward) } else { ("shift+tab", "before", Taken::LeavesBack) };
        let mut at = start;
        loop {
            let ahead = if forward { stops.range(at + 1..).next() } else { stops.range(..at).next_back() };
            let mut taken = page.key(key);
            if page.focus() == at.to_string() {
                assert!(!around, "{key} stays on {at}");
                taken = page.key(key);
            }
            let to = page.focus();
            if to == end || taken == leaves {
                assert_eq!(taken == leaves, !around);
                assert!(ahead.is_none_or(|a| a.abs_diff(at) > 30), "{key} from {at} passes {ahead:?}");
                left += 1;
                break;
            }
            let to: usize = to.parse().unwrap();
            let enters_a_list = form == 4 && to / 12 != at / 12;
            let of = |row: usize| if enters_a_list { row / 12 } else { row };
            assert_eq!(Some(of(to)), ahead.map(|&a| of(a)), "{key} from {at} to {to}");
            at = to;
            let focused = page.view.focused().unwrap();
            is_on_screen(&mut page, focused);
            found += 1;
        }
    }
    println!("LONG {found} found, {left} left");
    assert!(found > 0 && left > 0);
}

#[test]
fn the_keyboard_reaches_every_control_in_random_lists() {
    let controls = [SLIDER, SEGMENTS, COMBO_BOX, "Button(\"press\") {}", "Toggle(isOn: $on)"];
    let lists = [
        ("ScrollView { List { for r in range(4) key r {", "} } }.frame(height: 400)"),
        (
            "ScrollView(.horizontal) { List(.horizontal) { for r in range(4) key r {",
            "} } }.frame(width: 4000, height: 200)",
        ),
        ("ScrollView { LazyGrid(columns: 2, spacing: 2) { for r in range(4) key r {", "} } }.frame(height: 400)"),
    ];
    let mut random = Random(setting("LOOM_FUZZED_SEED", 0x9FB2_1C65_1E98_DF25));
    for _ in 0..setting("LOOM_FUZZED_ROUNDS", 150) {
        let (open, close) = lists[random.below(3)];
        let stack = ["HStack", "VStack"][random.below(2)];
        let row: Vec<String> =
            (0..1 + random.below(3)).map(|i| format!("{}.id(\"row\\(r) {i}\")", controls[random.below(5)])).collect();
        let (before, after) = (controls[random.below(5)], controls[random.below(5)]);
        let source = format!(
            "state level = 0.5\nstate on = false\nstate at = 0\nstate titles = [\"x\", \"y\"]\nVStack {{\n{before}.id(\"before\")\n{open} {stack} {{\n{}\n}} {close}\n{after}.id(\"after\")\n}}",
            row.join("\n"),
        );
        let right_to_left = random.below(2) == 0;
        println!("REACHED right to left {right_to_left}\n{source}");
        let mut page = Page::open_quiet(&source, (4000.0, 1000.0));
        page.view.set_theme(Theme { right_to_left, ..Theme::default() });
        page.update();
        page.key("tab");
        let mut reached = vec![(page.focus(), page.view.focused().unwrap())];
        let mut at = 0;
        while let Some(&(_, from)) = reached.get(at) {
            at += 1;
            for name in ["tab", "shift+tab", "down", "up", "left", "right"] {
                assert_ne!(page.view.focus(To::Item(from.id, from.part)), 0);
                page.update();
                page.key(name);
                page.now += 1.0;
                page.update();
                if let Some(to) = page.view.focused().filter(|to| reached.iter().all(|r| r.1 != *to)) {
                    reached.push((page.focus(), to));
                }
            }
        }
        let names: BTreeSet<String> = reached.into_iter().map(|r| r.0).collect();
        let mut all: BTreeSet<String> =
            (0..4).flat_map(|r| (0..row.len()).map(move |i| format!("row{r} {i}"))).collect();
        all.extend(["before".into(), "after".into()]);
        assert_eq!(names, all, "the keyboard reaches each control");
    }
}

fn did(page: &mut Page, act: impl FnOnce(&mut Page)) -> BTreeSet<String> {
    let before = page.view.slots().to_vec();
    page.took();
    act(page);
    let mut out = BTreeSet::new();
    let after = page.view.slots().to_vec();
    for name in ["on", "level", "s0"] {
        let slot = page.view.slot(name).unwrap();
        if before[slot] != after[slot] {
            out.insert(format!("sets {name}"));
        }
    }
    let log = page.view.slot("log").unwrap();
    let said = after[log].as_list().unwrap().iter().skip(before[log].as_list().unwrap().len());
    out.extend(said.map(|v| v.as_str().unwrap().to_string()).filter(|s| !s.starts_with("focused")));
    for (slot, value) in before.into_iter().enumerate() {
        page.view.set(slot, value);
    }
    page.update();
    out.extend(page.took().into_iter().filter(|e| !e.starts_with("scroll")));
    out
}

fn by_click(page: &mut Page) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for at in 0..20 * 37 {
        let (x, y) = ((at % 20 * 20 + at / 20 % 20) as f64 + 0.25, (at / 20 * 16) as f64 + 0.25);
        let p = Pointer { clicks: 1, x, y, time: page.now, ..Pointer::default() };
        out.extend(did(page, |page| {
            let flags = page.view.pointer(&Pointer { action: DOWN, ..p }).flags;
            press_focuses(page, flags);
            page.view.pointer(&Pointer { action: UP, ..p });
        }));
    }
    out
}

type Named = (u32, String, u32);

fn named(page: &Page, item: u32, part: u32) -> Named {
    let items = page.view.items();
    (items.node(item), format!("{:?}", items.scope(item)), part)
}

fn focus_again(page: &mut Page, found: &[(Named, usize, &str)], at: usize) -> bool {
    let (name, from, key) = &found[at];
    let entries = page.view.drawing().unwrap().entries();
    let there = entries.iter().find(|e| named(page, e.item, name.2) == *name).map(|e| e.id);
    match there {
        Some(id) => _ = page.view.focus(To::Item(id, name.2)),
        None => {
            if *from == at || !focus_again(page, found, *from) {
                return false;
            }
            page.send(key, 0, true, false);
        }
    }
    page.update();
    page.view.focused().is_some_and(|s| named(page, s.item, s.part) == *name)
}

fn by_key(page: &mut Page) -> BTreeSet<String> {
    page.view.focus(To::First);
    page.update();
    let mut out = did(page, |page| _ = page.send("return", 0, true, false));
    let first = page.view.focused().map(|s| (named(page, s.item, s.part), 0, ""));
    let mut found: Vec<(Named, usize, &str)> = first.into_iter().collect();
    let mut at = 0;
    while at < found.len() {
        for key in ["tab", "shift+tab", "up", "down", "left", "right", "home", "end"] {
            if !focus_again(page, &found, at) {
                break;
            }
            out.extend(did(page, |page| {
                page.send(key, 0, true, false);
            }));
            let now = page.view.focused().map(|s| named(page, s.item, s.part));
            if let Some(now) = now.filter(|n| found.iter().all(|f| f.0 != *n)) {
                found.push((now, at, key));
                out.extend(did(page, |page| _ = page.send("return", 0, true, false)));
            }
        }
        at += 1;
    }
    out
}

fn page_that_keys_can_work(random: &mut Random) -> String {
    let source = wide_page(random)
        .replace("\"none\"", "\"group\"")
        .replace("\"checkBox\"", "\"button\"")
        .replace("\"radioButton\"", "\"button\"")
        .replace(".takesFocus(false)", "")
        .replace(".focusable(", ".focusable(true || ")
        .replace(" \\(x) \\(y)", "")
        .replace("meta takesTab = true", "")
        .replace("meta structuralAnimation = 0.2", "");
    source.split("\non key").next().unwrap().to_string()
}

fn controls_that_move(random: &mut Random) -> String {
    let flips = ["Toggle", "CheckBox", "RadioButton"][random.below(3)];
    let control = match random.below(8) {
        0 => format!("{flips}(value: on)"),
        1 => format!("{flips}(value: on).onTap {{ log.append(\"own\") }}"),
        2 => format!("{flips}(value: on).onChange {{ on = newValue }}"),
        3 => format!("{flips}(isOn: $on)"),
        4 => "ComboBox(titles: titles, selected: 0)".into(),
        5 => "Segments(titles: titles, selected: 0)".into(),
        6 => "Progress(value: 0.5)".into(),
        _ => "Spinner()".into(),
    };
    let around = ["", ".onTap { log.append(\"tap\") }", ".onLongPress { log.append(\"hold\") }"];
    let (inner, outer) = (around[random.below(3)], around[random.below(3)]);
    format!(
        "VStack {{ VStack {{ for r in rows key r {{ {control} }}.onMove {{ rows.move(from: from, to: to) }} }}{inner} }}{outer}\n"
    )
}

fn middle_of_a_row_stop(page: &mut Page, random: &mut Random) -> Option<(f64, f64)> {
    let drawing = page.view.drawing()?;
    let rows: Vec<u64> = drawing.entries().iter().filter(|e| drawing.is_row_stop(e.item)).map(|e| e.id).collect();
    let id = *rows.get(random.below(rows.len().max(1)))?;
    let c = page.view.corners(id, page.now)?;
    Some(((c[0].0 + c[2].0) / 2.0, (c[0].1 + c[2].1) / 2.0))
}

#[test]
fn a_key_does_again_what_a_click_did() {
    let mut random = Random(setting("LOOM_REPEATED_SEED", 0xA076_1D64_78BD_642F));
    let (mut repeated, mut rows_without_a_tap, mut controls) = (0, 0, 0);
    for round in 0..setting("LOOM_REPEATED_ROUNDS", 100) {
        let mut source = page_that_keys_can_work(&mut random);
        if round % 2 == 1 {
            source = source.replace("HStack {", "ZStack {");
        }
        if round % 4 < 2 {
            let around = "to: to) } }.onLongPress { log.append(\"hold\") } }.onTap { log.append(\"tap\") }.frame(";
            source = source.replace("to: to) } } }.frame(", around);
        }
        if round % 3 == 0 {
            source = source.replacen("VStack {\n", &format!("VStack {{\n{}", controls_that_move(&mut random)), 1);
        }
        println!("REPEATED\n{source}");
        let mut page = Page::open_quiet(&source, SIZE).find_links();
        for _ in 0..8 {
            let mut at = (random.below(400) as f64 + 0.25, random.below(600) as f64 + 0.25);
            if random.below(2) == 0 {
                at = middle_of_a_row_stop(&mut page, &mut random).unwrap_or(at);
            }
            let (x, y) = at;
            let kind = if random.below(3) == 0 { TOUCH } else { 0 };
            println!("CLICK {x} {y} kind {kind}");
            let (mut on_a_field, mut focused, mut pressed, mut works) = (false, 0, 0, false);
            let clicked = did(&mut page, |page| {
                for action in [DOWN, UP] {
                    let p = Pointer { kind, action, clicks: 1, x, y, time: page.now, ..Pointer::default() };
                    let result = page.view.pointer(&p);
                    on_a_field |= page.takes_keyboard(result.item) != 0;
                    if action == DOWN {
                        pressed = result.item;
                    } else {
                        works = page.work_control(pressed);
                    }
                    focused |= press_focuses(page, result.flags);
                }
            });
            let is_row = |s: Spot| s.id == focused && page.view.drawing().unwrap().is_row_stop(s.item);
            if on_a_field || clicked.is_empty() && !page.view.focused().is_some_and(is_row) {
                continue;
            }
            if works && page.view.focused().is_none_or(|s| s.id != pressed) {
                continue;
            }
            rows_without_a_tap += usize::from(clicked.is_empty());
            let look = |s: Spot| page.view.drawing().unwrap().look_of(s.item);
            let is_control = |s| is_row(s) && look(s).is_some_and(|l| matches!(l.content, Content::Control(_)));
            controls += usize::from(page.view.focused().is_some_and(is_control));
            let pressed = did(&mut page, |page| _ = page.send("return", 0, true, false));
            assert_eq!(pressed, clicked, "Return, with the focus on {:?}", page.view.focused());
            repeated += 1;
        }
    }
    println!("REPEATED {repeated}, on rows without a tap {rows_without_a_tap}, on controls that move {controls}");
    assert!(repeated > 0 && rows_without_a_tap > 0 && controls > 0);
}

#[test]
fn what_a_click_does_a_key_does_too() {
    let mut random = Random(setting("LOOM_CLICKED_SEED", 0x9E6C_63D0_876A_68EE));
    let mut all = 0;
    for round in 0..setting("LOOM_CLICKED_ROUNDS", 12) {
        let mut page = Page::open_quiet(&page_that_keys_can_work(&mut random), SIZE);
        if round % 2 == 1 {
            turn(&mut page, false);
        }
        for _ in 0..random.below(8) {
            let (name, value) = random_change(&mut random);
            if name == "rows" {
                continue;
            }
            println!("SET {name} {value:?}");
            let slot = page.view.slot(name).unwrap();
            page.view.set(slot, value);
        }
        page.update();
        keep_inside(&mut page);
        let clicked = by_click(&mut page);
        let keyed = by_key(&mut page);
        all += clicked.len();
        let missing: Vec<&String> = clicked.difference(&keyed).filter(|s| *s != "sets on").collect();
        assert!(missing.is_empty(), "no key does {missing:?}, only {keyed:?}");
    }
    println!("CLICKED {all}");
}
