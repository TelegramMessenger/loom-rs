use std::collections::HashMap;
use std::fmt::Write;
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::next::{Options, compile};
use loom_page::curve::Curve;
use loom_page::drawing::{CHANGE_ADDED, CHANGE_ANIMATIONS, Content, Look, Style, Text};
use loom_page::host::{Format, Host};
use loom_page::keyframes::Track;
use loom_page::layout::{Rect, TextSize};
use loom_page::look::{Font, NamedFont, Theme};
use loom_page::motion::{FRAME, OFFSET, Running};
use loom_page::pointer::{DOWN, LEFT, MOUSE, MOVE, Pointer, UP};
use loom_page::transition::SHIFT;
use loom_page::view::{Logic, View};
use loom_page::{Document, Value};

const WIDTH: f64 = 300.0;
const SCALES: [f64; 5] = [1.0, 1.25, 1.5, 2.0, 8.0];
const PIXELS: f64 = 2.0;

struct Random(u64);

impl Random {
    fn of(seed: u64) -> Random {
        let mut random = Random(seed.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        for _ in 0..8 {
            random.below(2);
        }
        random
    }

    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }

    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    fn of_these<'a>(&mut self, these: &[&'a str]) -> &'a str {
        these[self.below(these.len())]
    }
}

const FEATURES: [&str; 15] = [
    "containers",
    "views",
    "structure",
    "curves",
    "hidden",
    "scrolls",
    "parts",
    "matched",
    "rows",
    "keys",
    "resized",
    "turned",
    "others",
    "lists",
    "drags",
];

struct Page {
    random: Random,
    features: u32,
    curve: &'static str,
    matched: usize,
}

const CURVES: [&str; 5] = [
    ".animation(.easeOut(1), for: .all)",
    ".animation(.spring(duration: 0.5, bounce: 0.3), for: .all)",
    ".animation(.easeOut(1).delay(0.2), for: .all)",
    ".animation(.linear(0.4), for: .all)",
    ".animation(.easeInOut(2), for: .all)",
];

const MOVES: &str = ".onMove { e =>
    let to = e.before == nil ? rows.count() : rows.findIndex(row => row == e.before)
    rows.move(from: rows.findIndex(row => row == e.key), before: to)
}";

impl Page {
    fn has(&self, feature: &str) -> bool {
        self.features & 1 << FEATURES.iter().position(|f| *f == feature).unwrap() != 0
    }

    fn state(&mut self) -> &'static str {
        self.random.of_these(&["a", "a", "b", "c"])
    }

    fn number(&mut self, from: usize, to: usize) -> String {
        let mut one = || (from + self.random.below(to - from)) & !1;
        let (x, y) = (one(), one());
        if self.random.one_in(2) { format!("({} ? {x} : {y})", self.state()) } else { x.to_string() }
    }

    fn moves(&mut self, out: &mut String, feature: &str) {
        if self.has(feature) && !self.random.one_in(3) {
            let curve = if self.has("curves") { self.random.of_these(&CURVES) } else { self.curve };
            if let Some(still) = CURVES.iter().find_map(|curve| out.strip_suffix(curve)) {
                out.truncate(still.len());
            }
            *out += curve;
        }
    }

    fn leaf(&mut self) -> String {
        let mut out = match self.random.below(8) {
            0 => format!("Text({} ? \"one\" : \"two and three\").textTransition(.fade)", self.state()),
            1 => format!("Text({} ? \"On\" : \"Switched off\")", self.state()),
            2 => format!("Rectangle().fill(.red).frame(height: {})", self.number(6, 20)),
            3 => format!(
                "Rectangle().fill(.red).frame(width: {}, height: 10).offset(x: {})",
                self.number(6, 60),
                self.number(0, 20)
            ),
            4 => format!("Text(\"word\").frame(width: {})", self.number(30, 80)),
            6 if self.has("others") => {
                let state = self.state();
                let control = self.random.of_these(&["Toggle(STATE)", "Slider(STATE ? 0.2 : 0.8)", "Divider()"]);
                control.replace("STATE", state)
            }
            5 if self.has("keys") => {
                let track = self.random.of_these(&["x: [0, 12, 4]", "opacity: [0.2, 1]"]);
                format!(
                    "Rectangle().fill(.red).frame(width: 20, height: 10).keyframes({track}, duration: 0.8, restart: a)"
                )
            }
            _ => format!("Rectangle().fill(.red).frame(width: {}, height: {})", self.number(6, 60), self.number(6, 20)),
        };
        if self.random.one_in(5) {
            out += self.random.of_these(&[
                ".alignSelf(SIDE)",
                ".alignSelf(.center)",
                ".margin(leading: 6)",
                ".margin(trailing: 8)",
            ]);
        }
        self.moves(&mut out, "views");
        out
    }

    fn comes_and_goes(&mut self, view: String, own: &str) -> String {
        let transition = self.random.of_these(&[
            "",
            ".transition(.fade)",
            ".transition(.slide(.trailing) + .fade, out: .fade)",
            ".transition(.slide(.leading) + .fade, out: .fade)",
            ".transition(.scale(from: 0.6) + .fade, out: .fade)",
        ]);
        let transition = if transition.is_empty() { own } else { transition };
        let not = self.random.of_these(&["", "!"]);
        let state = self.state();
        if self.has("hidden") && self.random.one_in(2) {
            format!("{view}{transition}.hidden({not}{state})")
        } else {
            format!("if {not}{state} {{ {view}{transition} }}")
        }
    }

    fn view(&mut self, depth: usize) -> String {
        let view = if depth == 0 || self.random.one_in(4) { self.leaf() } else { self.container(depth) };
        if self.random.one_in(3) { self.comes_and_goes(view, "") } else { view }
    }

    fn setting(&mut self) -> String {
        let badge = "Text(\"new\").padding(h: 4).background(.blue)";
        let (badge, more) = (
            self.comes_and_goes(badge.into(), ".transition(.fade)"),
            self.comes_and_goes("Text(\"A line below\")".into(), ""),
        );
        let mut out = format!(
            "HStack(spacing: 8) {{\nRectangle().fill(.green).frame(width: 20, height: 20)\n\
             VStack(spacing: 2) {{\nText({} ? \"Name\" : \"A longer name\")\n{more}\n}}\n\
             Spacer()\nHStack(spacing: 4) {{\n{badge}\nText({} ? \"3\" : \"1,204\")\n}}\n}}.padding(h: 12)",
            self.state(),
            self.state(),
        );
        self.moves(&mut out, "containers");
        out
    }

    fn rows(&mut self) -> String {
        let mut row = format!(
            "HStack(spacing: 4) {{\nText(\"row \\(row)\")\nSpacer()\nRectangle().fill(.red).frame(width: 10 + row * 2, height: 10)\n}}\
             .transition({})",
            self.random.of_these(&[
                ".fade",
                ".slide(.trailing) + .fade, out: .fade",
                ".slide(.leading) + .fade, out: .fade",
            ])
        );
        self.moves(&mut row, "views");
        let around = self.random.of_these(&["VStack(spacing: 2)", "HStack(spacing: 2)"]);
        let drags = if self.has("drags") { MOVES } else { "" };
        format!("{around} {{\nfor row in rows key row {{\n{row}\n}}{drags}\n}}")
    }

    fn list(&mut self) -> String {
        let mut row = format!(
            "HStack(spacing: 4) {{\nText(\"row \\(row)\")\nSpacer()\nText({} ? \"on\" : \"turned off\")\n}}.padding(h: 6)",
            self.state()
        );
        let sticks = self.random.one_in(2);
        self.moves(&mut row, "views");
        if sticks {
            row = format!("if row % 4 == 1 {{\n{row}.sticky()\n}} else {{\n{row}\n}}");
        }
        match self.random.below(4) {
            0 => format!("ScrollView {{\nList(spacing: 4, columns: 3) {{\nfor row in rows key row {{\n{row}\n}}\n}}\n}}.frame(height: 40)"),
            1 => "ScrollView(.horizontal) {\nList(.horizontal, spacing: 4) {\nfor row in range(b ? 40 : 30) key row {\nText(\"r\\(row)\")\n}\n}\n}.frame(height: 20)".into(),
            2 => format!("ScrollView {{\nList(spacing: 2) {{\nfor row in range(a ? 40 : 30) key row {{\n{row}\n}}\n}}\n}}.frame(height: 60)"),
            _ => format!("ScrollView {{\nList {{\nfor row in rows key row {{\n{row}\n}}\n}}\n}}.frame(height: 40)"),
        }
    }

    fn container(&mut self, depth: usize) -> String {
        if self.random.one_in(6) {
            return self.setting();
        }
        if self.has("rows") && self.random.one_in(3) {
            return self.rows();
        }
        if self.has("lists") && self.random.one_in(2) {
            return self.list();
        }
        let mut inside: Vec<String> = (0..1 + self.random.below(4)).map(|_| self.view(depth - 1)).collect();
        if self.random.one_in(4) {
            let at = self.random.below(inside.len() + 1);
            inside.insert(at, "Spacer()".into());
        }
        let side = self.random.of_these(&["leading", "trailing", "center"]);
        let gap = self.random.of_these(&["0", "4"]);
        let other = self.has("others") && self.random.one_in(2);
        let kind = self.random.below(if self.has("scrolls") { 8 } else { 6 });
        let in_row = kind == 7 || (kind < 2 && !other) || (kind == 3 && other);
        let side_here = if in_row { ".center" } else { ".trailing" };
        let body = inside.join("\n").replace("SIDE", side_here);
        let packed = body.replace("Spacer()", "");
        let mut frame = if kind > 5 { vec!["height: 40".to_string()] } else { Vec::new() };
        let mut out = match kind {
            0 if other => format!("Grid(columns: 2, spacing: {gap}, rowSpacing: {gap}) {{\n{packed}\n}}"),
            1 if other => format!("Wrap(spacing: {gap}, rowSpacing: {gap}) {{\n{packed}\n}}"),
            2 if other => format!("ViewThatFits {{\n{packed}\n}}"),
            3 if other => {
                format!(
                    "HStack(spacing: {gap}) {{\nGroup {{\n{packed}\n}}.hidden({})\nText(\"end\")\n}}.justify(.center)",
                    self.state()
                )
            }
            0 | 1 => format!("HStack(spacing: {gap}) {{\n{body}\n}}.justify(.center)"),
            2 => format!("ZStack(alignment: .{side}) {{\n{packed}\n}}"),
            6 => {
                format!("ScrollView {{\nVStack {{\n{packed}\n}}.justify(.center)\n}}")
            }
            7 => format!("ScrollView(.horizontal) {{\nHStack {{\n{packed}\n}}.justify(.center)\n}}"),
            _ => format!("VStack(spacing: {gap}, alignment: .{side}) {{\n{body}\n}}.justify(.center)"),
        };
        if self.random.one_in(3) {
            out += self.random.of_these(&[".padding(6)", ".padding(leading: 10)"]);
        }
        if self.random.one_in(2) {
            frame.insert(0, format!("width: {}", self.number(40, 200)));
        }
        if !frame.is_empty() {
            write!(out, ".frame({})", frame.join(", ")).unwrap();
        }
        if self.random.one_in(3) {
            out += ".background(.gray)";
        }
        if self.has("parts") && self.random.one_in(4) {
            out += self.random.of_these(&[".direction(SAME)", ".direction(OTHER)"]);
        }
        self.moves(&mut out, "containers");
        out
    }

    fn written(&mut self) -> String {
        let mut inside: Vec<String> = (0..1 + self.random.below(3)).map(|_| self.view(2)).collect();
        if self.has("matched") {
            for name in 0..self.matched {
                let state = self.state();
                for not in ["", "!"] {
                    let mut view = self.container(1);
                    self.moves(&mut view, "containers");
                    write!(view, ".matchedGeometry(\"m{name}\")").unwrap();
                    inside.push(format!("HStack {{\nif {not}{state} {{ {view} }}\n}}"));
                }
            }
        }
        let content = if self.has("structure") { ".contentAnimation(.easeOut(1))" } else { "" };
        let side = self.random.of_these(&["leading", "trailing"]);
        format!(
            "extern color blue, gray, green, red\n\
             component Page($a: bool, b: bool = false, c: bool = false, $rows: [int]) {{\n\
             VStack(alignment: .{side}) {{\n{}\nSpacer()\n}}\
             .id(\"root\").onTap {{ withAnimation(.easeOut(1)) {{ a = !a }} }}{content}\n}}\n",
            inside.join("\n").replace("SIDE", ".trailing")
        )
    }
}

struct Measurer;

impl Host for Measurer {
    fn subscribe(&mut self, _: u64, _: u32, _: &[Value]) -> Option<Value> {
        None
    }

    fn unsubscribe(&mut self, _: u64) {}

    fn call(&mut self, _: u32, _: &[Value]) -> Value {
        Value::Null
    }

    fn string(&mut self, _: &str, _: &[Value]) -> Option<Rc<str>> {
        None
    }

    fn format(&mut self, _: Format, _: &[Value]) -> Option<Value> {
        None
    }

    fn locale(&mut self) {}

    fn read_rows(&mut self, _: u64, _: u64, _: u64) -> Vec<Value> {
        Vec::new()
    }

    fn measure_text(&mut self, text: &Text, max_width: f64) -> TextSize {
        let whole = text.runs.iter().map(|r| r.text.chars().count()).sum::<usize>() as f64 * 6.5;
        let width = whole.min(max_width.max(6.5));
        let lines = (whole / width.max(1.0)).ceil().max(1.0) as u32;
        let height = f64::from(lines) * 16.0;
        TextSize { width, height, baseline: 12.0, last_baseline: height - 4.0, lines }
    }

    fn measure(&mut self, _: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        None
    }
}

fn theme(right_to_left: bool) -> Theme {
    let body = Font { family: "".into(), size: 16.0, weight: 400, flags: 0 };
    let mut theme = Theme { right_to_left, ..Theme::default() };
    theme.fonts.insert("body".into(), NamedFont { font: body, line_height: 0.0 });
    theme
}

fn opened(source: &str, scale: f64, right_to_left: bool) -> View {
    let (same, other) = if right_to_left { (".rightToLeft", ".leftToRight") } else { (".leftToRight", ".rightToLeft") };
    let source = source.replace("SAME", same).replace("OTHER", other);
    let options = Options { component: Some("Page"), ..Options::default() };
    let mut view =
        shown(compile(&source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document, scale, right_to_left);
    for (name, value) in [("a", Value::Bool(false)), ("rows", Value::list([1, 2, 3].map(Value::Int).into()))] {
        view.give(view.slot(name).unwrap(), value);
    }
    view.update(0.0);
    view
}

fn shown(document: Document, scale: f64, right_to_left: bool) -> View {
    let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(Measurer));
    view.resize(WIDTH, WIDTH, scale);
    view.set_theme(theme(right_to_left));
    view
}

type Told = HashMap<u64, (Vec<Running>, Vec<Track>)>;

#[derive(Debug)]
enum Seen {
    Whole { id: u64, property: u32, components: u8, keys: ([f64; 4], [f64; 4]), start: f64, curve: Curve },
    Across { by: f64, to: f64, start: f64, curve: Curve },
}

impl PartialEq for Seen {
    fn eq(&self, other: &Seen) -> bool {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        match (self, other) {
            (Seen::Whole { keys: a, .. }, Seen::Whole { keys: b, .. }) => {
                let near = |a: &[f64; 4], b: &[f64; 4]| a.iter().zip(b).all(|(a, b)| close(*a, *b));
                self.kept() == other.kept() && near(&a.0, &b.0) && near(&a.1, &b.1)
            }
            (Seen::Across { by: a, to: c, .. }, Seen::Across { by: b, to: d, .. }) => {
                self.kept() == other.kept() && close(*a, *b) && close(*c, *d)
            }
            _ => false,
        }
    }
}

impl Seen {
    fn kept(&self) -> (u64, u32, u8, f64, Curve) {
        match *self {
            Seen::Whole { id, property, components, start, curve, .. } => (id, property, components, start, curve),
            Seen::Across { start, curve, .. } => (0, 0, 0, start, curve),
        }
    }
}

fn whole(run: &Running) -> Seen {
    let &Running { id, property, components, start, curve, .. } = run;
    Seen::Whole { id, property, components, keys: run.keys(), start, curve }
}

fn seen(run: &Running, style: &Style) -> Seen {
    let &Running { property, components, start, curve, .. } = run;
    let keys = run.keys();
    let rest = match property {
        FRAME => 0.0,
        SHIFT => style.shift.0,
        OFFSET => style.offset.0,
        _ => return whole(run),
    };
    if components != 1 {
        return whole(run);
    }
    Seen::Across { by: keys.0[0] - keys.1[0], to: keys.1[0] - rest, start, curve }
}

struct Mirrors {
    views: [View; 2],
    told: [Told; 2],
    turned: bool,
    width: f64,
    close: f64,
}

impl Mirrors {
    fn each(&mut self, mut change: impl FnMut(&mut View, bool)) {
        let turned = self.turned;
        for (k, view) in self.views.iter_mut().enumerate() {
            change(view, (k == 1) != turned);
        }
    }

    fn press(&mut self, action: u32, at: (f64, f64), now: f64) {
        for (x, view) in [at.0, self.width - at.0].into_iter().zip(&mut self.views) {
            let pointer =
                Pointer { action, kind: MOUSE, button: LEFT, clicks: 1, x, y: at.1, time: now, ..Pointer::default() };
            view.pointer(&pointer);
        }
    }

    fn sides(&mut self, k: usize, id: u64, now: f64) -> [f64; 4] {
        let corners = self.views[k].corners(id, now).unwrap();
        let least = |of: fn(&(f64, f64)) -> f64| corners.iter().map(of).fold(f64::INFINITY, f64::min);
        let most = |of: fn(&(f64, f64)) -> f64| corners.iter().map(of).fold(f64::NEG_INFINITY, f64::max);
        let (left, right) = (least(|c| c.0), most(|c| c.0));
        let (left, right) = if k == 1 { (self.width - right, self.width - left) } else { (left, right) };
        [left, right, least(|c| c.1), most(|c| c.1)]
    }

    fn untold(&mut self, now: f64) -> Option<String> {
        for (view, told) in self.views.iter().zip(&mut self.told) {
            let (drawing, animations) = (view.drawing().unwrap(), view.animations());
            let plays = |item: u32| (animations.runs(item).to_vec(), animations.tracks(item).to_vec());
            let entries = drawing.entries();
            for &(position, what) in drawing.changes().iter().filter(|c| c.1 & (CHANGE_ADDED | CHANGE_ANIMATIONS) != 0)
            {
                let entry = &entries[position as usize];
                let new = plays(entry.item);
                let old = told.insert(entry.id, new.clone()).filter(|_| what & CHANGE_ADDED == 0).unwrap_or_default();
                for r in &new.0 {
                    let known = old.0.iter().find(|o| o.id == r.id && o.end() > now);
                    if let Some(o) = known.filter(|o| whole(o) != whole(r)) {
                        return Some(format!("item {} keeps an id for another animation: {o:?} and {r:?}", entry.id));
                    }
                }
            }
            for entry in entries {
                let heard = told.get(&entry.id).cloned().unwrap_or_default();
                let played = plays(entry.item);
                let style = drawing.look(entry).style.as_deref().cloned().unwrap_or_default();
                let [heard, played] = [&heard, &played].map(|(runs, tracks)| {
                    let runs = runs.iter().filter(|r| r.end() > now).map(|r| seen(r, &style)).collect::<Vec<_>>();
                    (runs, tracks.iter().filter(|t| t.end() > now).cloned().collect::<Vec<_>>())
                });
                if heard != played {
                    return Some(format!("item {} plays {played:?}\nbut was told {heard:?}", entry.id));
                }
            }
        }
        None
    }

    fn twice(&self) -> Option<String> {
        for view in &self.views {
            for entry in view.drawing().unwrap().entries() {
                let runs = view.animations().runs(entry.item);
                let runs = runs.iter().map(|r| (r.property, r.components));
                let tracks = view.animations().tracks(entry.item).iter().map(|t| (t.property, t.components));
                let mut seen: Vec<(u32, u8)> = Vec::new();
                for (property, components) in runs.chain(tracks) {
                    if seen.iter().any(|s| s.0 == property && s.1 & components != 0) {
                        return Some(format!("item {} plays property {property} twice", entry.id));
                    }
                    seen.push((property, components));
                }
            }
        }
        None
    }

    fn differ(&mut self, now: f64) -> Option<String> {
        let [ids, others] = [0, 1].map(|k| {
            let drawing = self.views[k].drawing().unwrap();
            drawing.entries().iter().map(|e| (e.id, drawing.leaving(e))).collect::<Vec<_>>()
        });
        if ids != others {
            return Some(format!("other items: {ids:?} and {others:?}"));
        }
        let mut worst: Option<(f64, String)> = None;
        for (id, leaving) in ids {
            let [ltr, rtl] = [0, 1].map(|k| self.sides(k, id, now));
            let off = (0..4).map(|k| (ltr[k] - rtl[k]).abs()).fold(0.0, f64::max);
            if off > self.close && worst.as_ref().is_none_or(|w| off > w.0) {
                let leaving = if leaving { "leaving " } else { "" };
                worst = Some((off, format!("{leaving}item {id} is off by {off:.2}: {ltr:.1?} but {rtl:.1?}")));
            }
        }
        worst.map(|w| w.1)
    }
}

fn compared(seed: u64, features: u32) -> Option<String> {
    let mut random = Random::of(seed);
    let curve = CURVES[random.below(CURVES.len())];
    let matched = 1 + random.below(2);
    let mut page = Page { random, features, curve, matched };
    let source = page.written();
    let (resized, turned, scrolls) = (page.has("resized"), page.has("turned"), page.has("scrolls"));
    let (has_rows, lists, drags) = (page.has("rows"), page.has("lists"), page.has("drags"));
    let mut random = page.random;
    let scale = SCALES[random.below(SCALES.len())];
    let views = [opened(&source, scale, false), opened(&source, scale, true)];
    let mut pair = Mirrors { views, told: Default::default(), turned: false, width: WIDTH, close: PIXELS / scale };
    let mut story = String::new();
    let mut now = 1.0;
    let failed = |what: String, story: &str| Some(format!("{what}\nafter{story}\nat scale {scale}\n{source}"));
    if let Some(what) = pair.untold(0.0).or_else(|| pair.differ(0.0)) {
        return failed(format!("at rest, {what}"), &story);
    }
    for _ in 0..6 {
        match random.below(12) {
            8 | 9 if drags => {
                let mut at = (random.below(300) as f64 + 0.37, random.below(120) as f64 + 0.41);
                for (action, by) in [(DOWN, 0.0), (MOVE, 14.0), (MOVE, random.below(60) as f64), (UP, 0.0)] {
                    at = (at.0 + by, at.1 + by);
                    story += &format!("\n  {now:.2} pointer {action} at {at:?}");
                    if random.one_in(3) {
                        story += " with a";
                        pair.each(|view, _| toggle(view, "a"));
                    }
                    pair.press(action, at, now);
                    pair.each(|view, _| view.update(now));
                    for after in [0.0, 0.04] {
                        if let Some(what) = pair.untold(now).or_else(|| pair.differ(now + after)) {
                            return failed(format!("{after} s after a pointer, {what}"), &story);
                        }
                    }
                    now += [0.05, 0.1, 0.4][random.below(3)];
                }
            }
            0 | 1 => {
                story += &format!("\n  {now:.2} tap");
                pair.each(|view, _| assert!(view.tap("root")));
            }
            2 | 3 if has_rows || lists => {
                let mut rows = vec![1, 2, 3, 4, 5];
                rows.retain(|_| !random.one_in(3));
                if random.one_in(2) {
                    rows.reverse();
                }
                story += &format!("\n  {now:.2} rows {rows:?}");
                let rows = Value::list(rows.into_iter().map(Value::Int).collect());
                pair.each(|view, _| {
                    let slot = view.slot("rows").unwrap();
                    view.set(slot, rows.clone());
                });
            }
            4 if resized => {
                pair.width = [WIDTH, 240.0, 360.0][random.below(3)];
                story += &format!("\n  {now:.2} {} wide", pair.width);
                let width = pair.width;
                pair.each(|view, _| view.resize(width, WIDTH, scale));
            }
            5 if turned => {
                story += &format!("\n  {now:.2} turned");
                pair.turned = !pair.turned;
                pair.each(|view, right_to_left| view.set_theme(theme(right_to_left)));
            }
            6 | 7 if scrolls || lists => {
                let by = (random.below(20) * 2) as f64;
                story += &format!("\n  {now:.2} scrolled by {by}");
                pair.each(|view, _| scroll(view, by));
            }
            _ => {
                let names = [&["a"][..], &["b"], &["c"], &["a", "b"]][random.below(4)];
                story += &format!("\n  {now:.2} {names:?}");
                pair.each(|view, _| {
                    for name in names {
                        toggle(view, name);
                    }
                });
            }
        }
        pair.each(|view, _| view.update(now));
        if let Some(what) = pair.twice().or_else(|| pair.untold(now)) {
            return failed(what, &story);
        }
        let next = now + [0.0, 0.05, 0.1, 0.35, 0.6, 5.0][random.below(6)];
        for after in [0.0, 0.03, 0.1, 0.2, 0.33, 0.55, 0.9, 1.3, 2.1, 4.9] {
            if now + after > next {
                break;
            }
            if let Some(what) = pair.differ(now + after) {
                return failed(format!("{after} s after the last change, {what}"), &story);
            }
            for _ in 0..3 {
                let (x, y) = (random.below(300) as f64 + 0.37, random.below(120) as f64 + 0.41);
                let width = pair.width;
                let hits = [pair.views[0].item_at(x, y, now + after), pair.views[1].item_at(width - x, y, now + after)];
                if hits[0] != hits[1] {
                    return failed(format!("a click at {x}, {y} hits {hits:?}"), &story);
                }
            }
        }
        let until = [0, 1].map(|k| pair.views[k].animations().moving_until());
        if until[0].max(now) != until[1].max(now) {
            return failed(format!("one moves until {} and the other until {}", until[0], until[1]), &story);
        }
        now = next;
    }
    for later in [50.0, 60.0] {
        pair.each(|view, _| view.update(now + later));
    }
    if let Some(what) = pair.differ(now + 60.0) {
        return failed(format!("at rest again, {what}"), &story);
    }
    None
}

fn picture(view: &mut View, with_ids: bool, now: f64) -> Vec<String> {
    let mut out = vec![format!("size {:?}", view.natural_size())];
    let (drawing, layout) = (view.drawing().unwrap(), view.layout().unwrap());
    for (at, entry) in drawing.entries().iter().enumerate() {
        let mut look = drawing.look(entry).clone();
        if let Content::Text(text) = &mut look.content {
            text.layout = 0;
        }
        let id = if with_ids { entry.id } else { 0 };
        let place = (at, id, entry.parent, entry.end, drawing.leaving(entry));
        let frame = layout.frame(entry.item);
        let frame = Rect { x: frame.x + 0.0, y: frame.y + 0.0, ..frame };
        let sticky = layout.sticky(entry.item).map(|s| (s.inset, s.limit));
        let scroll = (layout.position(entry.item), layout.extent(entry.item), sticky);
        out.push(format!("{place:?} {frame:?} {scroll:?} {look:?}"));
        if with_ids {
            let runs = view.animations().runs(entry.item).to_vec();
            let plays = format!("  plays {runs:?} {:?}", view.animations().tracks(entry.item));
            out.push(plays.replace(&format!("item: {}, ", entry.item), ""));
        }
    }
    if with_ids {
        out.push(format!("changes {:?} removed {:?}", drawing.changes(), drawing.removed()));
        out.push(format!("until {} next {}", view.animations().moving_until().max(now), view.next()));
        out.extend(std::iter::from_fn(|| view.next_event()).map(|event| format!("{event:?}")));
    }
    out
}

fn first_other(a: &[String], b: &[String]) -> Option<String> {
    let at = (0..a.len().max(b.len())).find(|&k| a.get(k) != b.get(k))?;
    Some(format!("measured: {:?}\n    only: {:?}", a.get(at), b.get(at)))
}

fn change(view: &mut View, what: usize, random: &mut Random, scale: f64, has: [bool; 3]) -> String {
    let [has_rows, turned, scrolls] = has;
    match what {
        0 | 1 => {
            assert!(view.tap("root"));
            "tap".into()
        }
        2 | 3 if has_rows => {
            let mut rows = vec![1, 2, 3, 4, 5];
            rows.retain(|_| !random.one_in(3));
            if random.one_in(2) {
                rows.reverse();
            }
            let slot = view.slot("rows").unwrap();
            view.set(slot, Value::list(rows.iter().map(|&row| Value::Int(row)).collect()));
            format!("rows {rows:?}")
        }
        4 | 5 => {
            let size = ([WIDTH, 240.0, 360.0][random.below(3)], [WIDTH, f64::INFINITY][random.below(2)]);
            view.resize(size.0, size.1, scale);
            format!("size {size:?}")
        }
        6 if turned => {
            let right_to_left = random.one_in(2);
            view.set_theme(theme(right_to_left));
            format!("right to left {right_to_left}")
        }
        7 | 8 if scrolls => {
            let by = (random.below(20) * 2) as f64;
            scroll(view, by);
            format!("scrolled by {by}")
        }
        _ => {
            let name = random.of_these(&["a", "b", "c"]);
            toggle(view, name);
            name.into()
        }
    }
}

fn measured(seed: u64, features: u32, often: bool) -> Option<String> {
    let mut random = Random::of(seed);
    let curve = CURVES[random.below(CURVES.len())];
    let matched = 1 + random.below(2);
    let mut page = Page { random, features, curve, matched };
    let source = page.written();
    let has = [page.has("rows") || page.has("lists"), page.has("turned"), page.has("scrolls") || page.has("lists")];
    let mut random = page.random;
    let scale = SCALES[random.below(SCALES.len())];
    let right_to_left = random.one_in(3);
    let mut views = [opened(&source, scale, right_to_left), opened(&source, scale, right_to_left)];
    let mut story = String::new();
    let mut now = 1.0;
    for _ in 0..8 {
        let changes = 1 + random.below(3);
        let mut sizes = Vec::new();
        for k in 0..changes {
            let what = random.below(12);
            let mut same = Random(random.0);
            let told = change(&mut views[0], what, &mut random, scale, has);
            change(&mut views[1], what, &mut same, scale, has);
            story += &format!("\n  {now:.2} {told}");
            if often || k + 1 == changes {
                sizes.push(views[0].measure(now + 100.0));
                story += ", measured";
            }
        }
        if random.one_in(4) {
            let again = views[0].measure(now);
            if sizes.last() != Some(&again) {
                return Some(format!("measured {sizes:?} and then {again:?}\nafter{story}\n{source}"));
            }
        }
        views.iter_mut().for_each(|view| view.update(now));
        let size = views[0].natural_size();
        if sizes.last() != Some(&size) {
            return Some(format!("measured {sizes:?}, but it is {size:?}\nafter{story}\n{source}"));
        }
        let [a, b] = &mut views;
        if !often && let Some(what) = first_other(&picture(a, true, now), &picture(b, true, now)) {
            return Some(format!("{what}\nafter{story}\nat scale {scale}\n{source}"));
        }
        now += [0.0, 0.05, 0.1, 0.35, 0.6, 5.0][random.below(6)];
    }
    for later in [50.0, 60.0] {
        views.iter_mut().for_each(|view| view.update(now + later));
    }
    let [a, b] = &mut views;
    let what = if often && has[2] {
        let drawing = a.drawing().unwrap();
        let left = drawing.entries().iter().find(|e| drawing.leaving(e))?;
        format!("{:?} never leaves", drawing.look(left))
    } else {
        first_other(&picture(a, false, now + 60.0), &picture(b, false, now + 60.0))?
    };
    Some(format!("at rest, {what}\nafter{story}\nat scale {scale}\n{source}"))
}

fn toggle(view: &mut View, name: &str) {
    let slot = view.slot(name).unwrap();
    let was = view.slots()[slot] == Value::Bool(true);
    view.set(slot, Value::Bool(!was));
}

fn scroll(view: &mut View, by: f64) {
    let layout = view.layout().unwrap();
    let drawing = view.drawing().unwrap();
    let mut found = Vec::new();
    for entry in drawing.entries() {
        if let Some(extent) = layout.extent(entry.item) {
            let at = layout.position(entry.item).unwrap_or(0.0);
            let to = if extent.min < 0.0 { (at - by).max(extent.min) } else { (at + by).min(extent.max) };
            found.push((entry.id, to));
        }
    }
    for (id, to) in found {
        view.scrolled(id, to, to);
    }
}

fn setting(name: &str, otherwise: u64) -> u64 {
    std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(otherwise)
}

const THREE_MOVES_AT_ONCE_OR_IN_A_HIDDEN_GROUP_THAT_LEAVES: [u64; 33] = [
    843, 2693, 3008, 3391, 4641, 4658, 5565, 6977, 7257, 8715, 11106, 13340, 17669, 19256, 19650, 19866, 20033, 24809,
    24938, 25390, 25604, 25815, 27241, 27512, 28154, 28247, 28440, 28523, 29280, 29443, 30386, 33189, 35326,
];

#[test]
fn a_random_page_moves_as_its_mirror() {
    let first = setting("LOOM_MIRRORED_SEED", 0);
    let rounds = setting("LOOM_MIRRORED_ROUNDS", 200);
    let known = THREE_MOVES_AT_ONCE_OR_IN_A_HIDDEN_GROUP_THAT_LEAVES;
    let mut wrong = 0;
    for seed in first..first + rounds {
        let mut random = Random::of(seed ^ 0xABCD);
        let features = (0..FEATURES.len()).fold(0, |all, k| all | u32::from(random.one_in(3)) << k);
        match compared(seed, features) {
            Some(what) if !known.contains(&seed) => {
                wrong += 1;
                println!("seed {seed}: {what}");
            }
            None if known.contains(&seed) => {
                wrong += 1;
                println!("seed {seed} moves as its mirror now: take it from the known ones");
            }
            _ => {}
        }
    }
    assert_eq!(wrong, 0, "of {rounds} pages");
}

fn all_measured(often: bool) {
    let first = setting("LOOM_MEASURED_SEED", 0);
    let rounds = setting("LOOM_MEASURED_ROUNDS", 400);
    let mut wrong = Vec::new();
    for seed in first..first + rounds {
        let mut random = Random::of(seed ^ 0xABCD);
        let features = (0..FEATURES.len()).fold(0, |all, k| all | u32::from(random.one_in(3)) << k);
        if let Some(what) = measured(seed, features, often) {
            if wrong.len() < 5 {
                println!("seed {seed}: {what}");
            }
            wrong.push(seed);
        }
    }
    assert!(wrong.is_empty(), "{} of {rounds} pages: {wrong:?}", wrong.len());
}

#[test]
fn a_page_that_is_measured_before_an_update_looks_and_moves_as_one_that_only_updates() {
    all_measured(false);
}

#[test]
fn a_page_that_is_measured_between_changes_ends_as_one_that_only_updates_unless_it_scrolls() {
    all_measured(true);
}

#[test]
fn a_view_of_an_old_page_that_slides_from_its_leading_edge_moves_as_its_mirror() {
    let source = r#"
state on = false
VStack {
    HStack(spacing: 4) {
        Rect().frame(width: 20, height: 10)
        if on { Rect().frame(width: 40, height: 10).transition(.slideLeading) }
        Spacer()
    }.padding(horizontal: 12)
}"#;
    let libraries = loom_compiler::libraries::Libraries::standard();
    let options = loom_compiler::Options {
        prelude: None,
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let document = loom_compiler::compile(source, &options).unwrap().document;
    let views = [false, true].map(|right_to_left| {
        let mut view = shown(document.clone(), 1.0, right_to_left);
        view.update(0.0);
        view
    });
    let mut pair = Mirrors { views, told: Default::default(), turned: false, width: WIDTH, close: 0.01 };
    for now in [1.0, 5.0] {
        pair.each(|view, _| {
            toggle(view, "on");
            view.update(now);
        });
        let [first, last] = [0.0, 3.0].map(|after| pair.sides(0, slider(&pair), now + after)[0]);
        assert!(now > 1.0 || first < last - 10.0, "it comes from {first} to {last}");
        for after in [0.0, 0.05, 0.1, 0.2, 3.0] {
            assert_eq!(pair.differ(now + after), None, "{after} s after the change at {now}");
        }
    }
}

fn slider(pair: &Mirrors) -> u64 {
    let drawing = pair.views[0].drawing().unwrap();
    drawing.entries().iter().find(|e| pair.views[0].layout().unwrap().frame(e.item).width == 40.0).unwrap().id
}
