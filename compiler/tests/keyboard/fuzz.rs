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
use crate::spoken::{COLUMN, HEAD, ROW, Random, Stack, TITLES, items, random_change, says_about, setting};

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

const NAMED_KEYS: [&str; 18] = [
    "Down",
    "Up",
    "Left",
    "Right",
    "Home",
    "End",
    "PageDown",
    "PageUp",
    "Space",
    "Enter",
    "Escape",
    "Cmd+K",
    "Backspace",
    "Delete",
    "Alt+Shift+Down",
    "Alt+Shift+Up",
    "Alt+Shift+Left",
    "Alt+Shift+Right",
];

const PILE: Stack = ["ZStack {", "}"];

const MOVES: &str = ".onMove { e => move(e.key, e.before) }";

const BESIDE: [&str; 4] = [
    "",
    "if r == s3 { Button(\"beside\").onTap { log.append(\"beside \\(r)\") } }\n",
    "for k in (r == s3 ? [2, 1] : [1, 2]) { Rectangle().frame(width: 9, height: 9).accessibility(k == s2 ? \"\" : \"part\") }\n",
    "Text(\"beside \\(r)\")\n",
];

#[derive(Clone, Copy)]
struct Shape {
    row: Stack,
    has_taps_around: bool,
}

const USUAL: Shape = Shape { row: ROW, has_taps_around: false };

const A_PAGER: usize = 4;

fn section(random: &mut Random, shape: Shape, out: &mut String) {
    let n = out.len();
    let ([row, end_of_row], [column, end_of_column]) = (shape.row, COLUMN);
    let kind = random.below(16);
    let (open, close) = match kind {
        0 => (
            format!("ScrollView {{ List {{ for r in rows {{ {row}"),
            format!("{end_of_row} }} }} }}.frame(height: 200)"),
        ),
        1 => (
            format!("ScrollView {{ List {{ for r in rows {{ if r % 5 == 0 {{ Text(\"head\").sticky() }}\n{column}"),
            format!("{end_of_column} }} }} }}.frame(height: 200)"),
        ),
        2 => (
            format!("ScrollView {{ List(columns: 3, spacing: 2) {{ for r in rows {{ {column}"),
            format!("{end_of_column}.onTap {{ log.append(\"tap cell \\(r)\") }} }} }} }}.frame(height: 200)"),
        ),
        3 => (
            format!("ScrollView(.horizontal) {{ List(.horizontal) {{ for r in rows {{ {column}"),
            format!(
                "{end_of_column}.onTap {{ log.append(\"tap across \\(r)\") }} }} }} }}.frame(width: 200, height: 100)"
            ),
        ),
        A_PAGER => {
            ("Pager($s1) { Button(\"page\").onTap { } Group {".into(), "} }.frame(width: 300, height: 150)".into())
        }
        5 => (
            format!("ViewThatFits {{ {row}"),
            format!("{end_of_row}\nText(\"short\").onTap {{ log.append(\"tap short\") }} }}"),
        ),
        6 => (
            format!("if s{} != 1 {{ {column}", random.below(4)),
            format!("{end_of_column}.animation(.spring(duration: 0.5), for: .all) }}"),
        ),
        7 => (
            format!(
                "Button(\"go\").onTap {{ ui.focus(\"place\\({})\") }}.id(\"place{}\")\n{column}",
                random.below(6),
                n % 6
            ),
            format!("{end_of_column}.onFocus {{ e => log.append(\"focused \\(e.focused)\") }}"),
        ),
        8 => (
            format!("ScrollView {{ List {{ for r in rows {{ {}{row}", BESIDE[random.below(4)]),
            format!("{end_of_row}.movable(r != s1) }}{MOVES}"),
        ),
        9 => (
            format!("{column} for r in rows {{ {}if r != s2 {{ {column}", BESIDE[random.below(4)]),
            format!(
                "{end_of_column} }} }}.onMove {{ e => log.append(\"moves \\(e.key) \\(e.before ?? 0)\"); move(e.key, e.before) }} {end_of_column}"
            ),
        ),
        10 => (
            format!("ScrollView(.horizontal) {{ List(.horizontal) {{ for r in rows {{ {column}"),
            format!("{end_of_column} }}{MOVES}"),
        ),
        11 => (
            format!(
                "{column} for r in rows.slice(0, 9) {{ {row} RadioButton(s1, r % 3) Text(\"R\") {end_of_row}.onTap {{ s1 = r % 3 }}.disabled(s2 == r % 4) }}"
            ),
            end_of_column.into(),
        ),
        12 => (
            format!(
                "{row} for r in rows.slice(0, 9) {{ if r % 7 != s3 {{ Text(\"R\").onTap {{ s1 = r % 3 }}.accessibility(role: .radioButton, selected: s1 == r % 3) }} }}"
            ),
            end_of_row.into(),
        ),
        13 => (
            format!(
                "{column} {column} for r in rows.slice(0, 9) {{ {row} RadioButton(s1, r % 3) Text(\"R\") {end_of_row}.onTap {{ s1 = r % 3 }} }}{MOVES} {end_of_column}"
            ),
            end_of_column.into(),
        ),
        _ => (column.into(), end_of_column.into()),
    };
    out.push_str(&open);
    out.push('\n');
    let start = out.len();
    items(random, 2, shape.row, out);
    if kind == A_PAGER {
        let inside = out.split_off(start).replace(" + 1) {", " + 1).slice(0, 5) {");
        out.push_str(&inside);
    }
    out.push_str(&close);
    let says = if matches!(kind, 6 | 7) { String::new() } else { says_about(random, n) };
    if matches!(kind, 8 | 10) {
        let size = if kind == 8 { "height: 200" } else { "width: 200, height: 100" };
        let (hold, tap) = match shape.has_taps_around {
            true if says.starts_with(".onTap") => (".onLongPress { log.append(\"hold\") }", ""),
            true => (".onLongPress { log.append(\"hold\") }", ".onTap { log.append(\"tap\") }"),
            false => ("", ""),
        };
        *out += &format!(" }}{hold} }}{tap}.frame({size})");
    }
    out.push_str(&says);
    out.push('\n');
}

struct Written {
    body: String,
    around: Stack,
    modifiers: String,
}

impl Written {
    fn source(&self) -> String {
        let Written { body, around: [open, close], modifiers } = self;
        format!("extern image star\n{HEAD}{open}\n{body}{close}{modifiers}\n}}\n")
    }
}

const SCROLLED: Stack = ["ScrollView { VStack(spacing: 8, alignment: .center) {", "}.justify(.center) }"];

fn wide_page(random: &mut Random, shape: Shape) -> Written {
    let mut body = String::new();
    for _ in 0..1 + random.below(3) {
        section(random, shape, &mut body);
    }
    let around = [SCROLLED, COLUMN][random.below(2)];
    let heard = |keys: &[&str], condition: &str, name: &str| -> String {
        let hears = |key| format!("\n.onKey(\"{key}\", when: {condition}) {{ log.append(\"{name} {key}\") }}");
        keys.iter().map(hears).collect()
    };
    let tab = heard(&["Tab", "Shift+Tab"], "s0 == 1", "key");
    let mut modifiers = ["", ".contentAnimation(.easeOut(0.2))", &tab][random.below(3)].to_string();
    modifiers += &match random.below(3) {
        0 => String::new(),
        1 => heard(&NAMED_KEYS, "s0 == 1", "key"),
        _ => {
            let turns = "\n.onKey(\"Cmd+K\") { withAnimation(.easeOut(0.3)) { s0 = (s0 + 1) % 3 } }";
            let fields = ["Down", "Up", "Home", "End", "Enter", "Escape", "Space"];
            format!("{turns}{}", heard(&fields, "s1 == 1", "field"))
        }
    };
    Written { body, around, modifiers }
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
        let written = wide_page(&mut random, USUAL);
        let source = written.source();
        println!("PAGE\n{source}");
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
        if !written.modifiers.contains("onKey") {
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

const SLIDER: &str = "Slider($level)";
const FIELD: &str = "TextField($name, placeholder: \"Name\")";

fn combo_box() -> String {
    format!("ComboBox(at) {TITLES}.onChange {{ now => at = now }}")
}

fn segments() -> String {
    format!("Segments($at) {TITLES}")
}

fn page_of(body: &str) -> String {
    let [open, close] = COLUMN;
    format!(
        "component Page {{\nstate level = 0.5\nstate name = \"\"\nstate on = false\nstate at = 0\nstate titles = [\"x\", \"y\"]\n{open}\n{body}\n{close}\n}}\n"
    )
}

#[test]
fn tab_gets_through_random_long_lists_where_few_rows_take_focus() {
    let mut random = Random(setting("LOOM_FUZZED_SEED", 0x5851_F42D_4C95_7F2D));
    let (mut found, mut left) = (0, 0);
    let (combo_box, segments) = (combo_box(), segments());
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
            1 => [SLIDER, FIELD, &segments][random.below(3)],
            2 => [SLIDER, FIELD, &combo_box, &segments][random.below(4)],
            _ => [SLIDER, FIELD, &combo_box][random.below(3)],
        };
        let cell = |row: &str| {
            format!(
                "if {named:?}.contains({row}) {{ {control}.frame(width: 90, height: 40).id(\"\\({row})\") }} else {{ Text(\"row\").frame(width: 90, height: 40) }}"
            )
        };
        let half = count / 2;
        let [column, end] = COLUMN;
        let list = match form {
            0 => format!("ScrollView {{ List {{ for r in range({count}) {{ {} }} }} }}", cell("r")),
            1 => format!(
                "ScrollView(.horizontal) {{ List(.horizontal) {{ for r in range({count}) {{ {} }} }} }}",
                cell("r")
            ),
            2 => format!(
                "ScrollView {{ List(columns: 3, spacing: 0) {{ for r in range({count}) {{ {} }} }} }}",
                cell("r")
            ),
            3 => format!(
                "ScrollView {{ List {{ for r in range({half}) {{ {} }}\nText(\"between\")\nfor r in range({}) {{ {} }} }} }}",
                cell("r"),
                count - half,
                cell(&format!("(r + {half})")),
            ),
            _ => format!(
                "ScrollView {{ List {{ for s in range({}) {{ {column} List {{ for r in range(12) {{ {} }} }} {end} }} }} }}",
                count.div_ceil(12),
                cell("(s * 12 + r)"),
            ),
        };
        let around = random.below(2) == 0;
        let button =
            |name: &str| if around { format!("Button(\"b\").onTap {{ }}.id(\"{name}\")") } else { String::new() };
        let source = page_of(&format!(
            "{}\n{list}.frame(width: 300, height: 200).id(\"list\")\n{}",
            button("before"),
            button("after"),
        ));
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
    let controls = [SLIDER, &segments(), &combo_box(), "Button(\"press\").onTap { }", "Toggle($on)"];
    let lists = [
        ("ScrollView { List { for r in range(4) {", "} } }.frame(height: 400)"),
        ("ScrollView(.horizontal) { List(.horizontal) { for r in range(4) {", "} } }.frame(width: 4000, height: 200)"),
        ("ScrollView { List(columns: 2, spacing: 2) { for r in range(4) {", "} } }.frame(height: 400)"),
    ];
    let mut random = Random(setting("LOOM_FUZZED_SEED", 0x9FB2_1C65_1E98_DF25));
    for _ in 0..setting("LOOM_FUZZED_ROUNDS", 150) {
        let (open, close) = lists[random.below(3)];
        let [stack, end] = [ROW, COLUMN][random.below(2)];
        let row: Vec<String> =
            (0..1 + random.below(3)).map(|i| format!("{}.id(\"row\\(r) {i}\")", controls[random.below(5)])).collect();
        let (before, after) = (controls[random.below(5)], controls[random.below(5)]);
        let source = page_of(&format!(
            "{before}.id(\"before\")\n{open} {stack}\n{}\n{end} {close}\n{after}.id(\"after\")",
            row.join("\n"),
        ));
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

fn page_that_keys_can_work(random: &mut Random, shape: Shape) -> Written {
    let mut written = wide_page(random, shape);
    let mut body = written
        .body
        .replace(".focusable(false)", "")
        .replace(".focusable(", ".focusable(true || ")
        .replace(" \\(e.x) \\(e.y)", "");
    for s in 0..4 {
        body = body
            .replace(&format!("role: .heading, hidden: s{s} == 0"), &format!("role: s{s} == 0 ? .group : .heading"))
            .replace(&format!(", selected: s{s} == 1"), "");
    }
    written.body =
        body.replace(", selected: s1 == r % 3", "").replace(".checkBox", ".button").replace(".radioButton", ".button");
    written.modifiers.clear();
    written
}

fn controls_that_move(random: &mut Random) -> String {
    let (control, value) = [("Toggle", ""), ("CheckBox", ""), ("RadioButton", ", true")][random.below(3)];
    let control = match random.below(8) {
        0 => format!("{control}(on{value})"),
        1 => format!("{control}(on{value}).onTap {{ log.append(\"own\") }}"),
        2 if value.is_empty() => format!("{control}(on).onChange {{ now => on = now }}"),
        2 => format!("{control}(on{value}).onChange {{ on = true }}"),
        3 => format!("{control}($on{value})"),
        4 => format!("ComboBox(0) {TITLES}"),
        5 => format!("Segments(0) {TITLES}"),
        6 => "Progress(0.5)".into(),
        _ => "Spinner()".into(),
    };
    let around = ["", ".onTap { log.append(\"tap\") }", ".onLongPress { log.append(\"hold\") }"];
    let (inner, outer) = (around[random.below(3)], around[random.below(3)]);
    let [open, close] = COLUMN;
    format!("{open} {open} for r in rows {{ {control} }}{MOVES} {close}{inner} {close}{outer}\n")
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
        let row = if round % 2 == 1 { PILE } else { ROW };
        let mut written = page_that_keys_can_work(&mut random, Shape { row, has_taps_around: round % 4 < 2 });
        if round % 3 == 0 {
            written.body.insert_str(0, &controls_that_move(&mut random));
        }
        let source = written.source();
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
        let source = page_that_keys_can_work(&mut random, USUAL).source();
        println!("PAGE\n{source}");
        let mut page = Page::open_quiet(&source, SIZE);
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
