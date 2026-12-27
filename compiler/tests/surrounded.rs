use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::libraries::Libraries;
use loom_compiler::{Options, compile};
use loom_page::drawing::{CHANGE_ADDED, Content, Entry, Kind, Look, Text};
use loom_page::host::{Format, Host};
use loom_page::layout::{Rect, TextSize};
use loom_page::look::{Surroundings, Theme, Wording};
use loom_page::motion::{BACKGROUND, BORDER_COLOR, FRAME, OFFSET, Running};
use loom_page::transition::{FADE, GROW, SHIFT};
use loom_page::view::{Logic, View};
use loom_page::{Document, Value};

const HEIGHT: f64 = 600.0;
const LIST: f64 = 40.0;
const WIDTHS: [f64; 3] = [200.0, 300.0, 400.0];
const CARDS: [u32; 3] = [0xffff_ffff, 0xff33_3333, 0xff77_7777];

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

    fn of_these<T: Copy>(&mut self, these: &[T]) -> T {
        these[self.below(these.len())]
    }
}

#[derive(Default)]
struct Texts {
    measured: HashSet<u64>,
    gone: HashSet<u64>,
}

struct App(Rc<RefCell<Texts>>);

impl Host for App {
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
        self.0.borrow_mut().measured.insert(text.layout);
        let size = 10.0 * text.wording.text_scale();
        let length: usize = text.runs.iter().map(|r| r.text.chars().count()).sum();
        let natural = (length + text.wording.language().len()) as f64 * size * 0.5;
        let width = natural.min(max_width.max(size));
        let lines = (natural / width.max(1.0)).ceil().max(1.0) as u32;
        let height = f64::from(lines) * size;
        TextSize { width, height, baseline: size, last_baseline: height, lines }
    }

    fn measure(&mut self, _: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        None
    }

    fn forget_text(&mut self, layout: u64) {
        assert!(self.0.borrow_mut().gone.insert(layout), "text {layout} is forgotten twice");
    }
}

#[derive(Clone, Copy, Debug)]
struct Around {
    card: u32,
    radius: i64,
    open: bool,
    text_scale: f64,
    language: &'static str,
    right_to_left: bool,
}

const FIRST: Around =
    Around { card: CARDS[0], radius: 12, open: false, text_scale: 1.0, language: "", right_to_left: false };

impl Around {
    fn change(&mut self, random: &mut Random) {
        match random.below(6) {
            0 | 1 => self.card = random.of_these(&CARDS),
            2 => self.radius = random.of_these(&[12, 18, 30]),
            3 => self.open = !self.open,
            4 => (self.text_scale, self.language) = random.of_these(&[(1.0, ""), (2.0, ""), (1.5, "it")]),
            _ => self.right_to_left = !self.right_to_left,
        }
    }

    fn theme(&self) -> Theme {
        let around = Surroundings {
            wording: Wording::new(self.text_scale, self.language),
            values: vec![("radius".into(), Value::Int(self.radius)), ("open".into(), Value::Bool(self.open))],
            ..Surroundings::default()
        };
        let mut theme = Theme { right_to_left: self.right_to_left, around: Some(around.into()), ..Theme::default() };
        theme.colors.insert("text".into(), 0xff10_1010);
        theme.colors.insert("card".into(), self.card);
        theme
    }
}

const STATES: &str = r#"state env_radius = 12
state env_open = false
state wide = false
state shown = false
state away = false
state word = "one"
state rows = [1, 2, 3]
on widen() { withAnimation(0.6) { wide = !wide } }
on widennow() { wide = !wide }
on show() { withAnimation(0.6) { shown = !shown } }
on shownow() { shown = !shown }
on hide() { away = !away }
on say() { word = word == "one" ? "three" : "one" }
on turn() { withAnimation(0.5) { rows = rows[0] == 1 ? [3, 1, 4] : [1, 2, 3] } }
"#;

const EVENTS: [&str; 7] = ["widen", "widennow", "show", "shownow", "hide", "say", "turn"];

const MOVES: [&str; 5] = [
    "",
    "",
    ".animation(duration: 1, curve: \"linear\")",
    ".animation(duration: 0.4, delay: 0.2)",
    ".colorAnimation(duration: 1, curve: \"linear\")",
];

const TRANSITIONS: [&str; 5] =
    ["", ".transition(.fade)", ".transition(.scale)", ".transition(.slideLeading)", ".transition(\"none\")"];

const WHEN: [&str; 7] =
    ["env_open", "!env_open", "env_radius > 20", "shown", "!shown", "away && !env_open", "shown && env_radius <= 20"];

fn piece(random: &mut Random, n: usize) -> String {
    let (moves, other) = (random.of_these(&MOVES), random.of_these(&MOVES));
    let (transition, when) = (random.of_these(&TRANSITIONS), random.of_these(&WHEN));
    let card = "Rect().background(.card)";
    match random.below(12) {
        0 => format!("{card}.frame(width: env_radius, height: 5).cornerRadius(3){moves}.id(\"p{n}\")"),
        1 => format!("{card}.frame(width: wide ? 80 : 40, height: 5){moves}.id(\"p{n}\")"),
        2 => format!("Text(env_open ? \"a longer text\" : \"short\"){moves}.id(\"p{n}\")"),
        3 => format!("{card}.frame(width: 9, height: 5).opacity({when} ? 0.5 : 1).offset(x: 3){moves}.id(\"p{n}\")"),
        4 => format!("if {when} {{ {card}.frame(width: 8, height: 5){transition}{moves}.id(\"p{n}\") }}"),
        5 => format!(
            "HStack(spacing: 2) {{\nText(word){moves}\n{card}.frame(width: 6, height: 5){other}\n}}\
             .hidden({when}){transition}.id(\"p{n}\")"
        ),
        6 => format!(
            "if {when} {{\n{card}.frame(width: 7, height: 5){moves}.matchedGeometry(\"m{n}\").id(\"p{n}a\")\n}} else {{\n\
             {card}.frame(width: 9, height: 8){other}.matchedGeometry(\"m{n}\").id(\"p{n}b\")\n}}"
        ),
        7 => format!("Text({when} ? \"large\" : word).contentTransition(\"fade\"){moves}.id(\"p{n}\")"),
        8 => format!(
            "Rect().frame(width: 5, height: 5)\
             .keyframes(background: [.card, .text], opacity: [1, 0], duration: 2, repeat: true).id(\"p{n}\")"
        ),
        9 => format!(
            "HStack(spacing: 4) {{\n{card}.frame(width: 6, height: 5){other}\nSpacer()\nText(word)\n}}\
             .frame(width: wide ? 120 : 60 + env_radius){moves}.id(\"p{n}\")"
        ),
        10 => format!(
            "for row in rows key row {{\n\
             HStack(spacing: 2) {{ Text(\"row \\(row)\"); {card}.frame(width: 4 + row, height: 5){other} }}\
             {transition}{moves}.id(\"p{n}r\\(row)\")\n}}"
        ),
        _ => format!(
            "ScrollView {{\nList(spacing: 2) {{\nfor i in range(40) key i {{ Text(\"line \\(i)\"){moves}.id(\"p{n}l\\(i)\") }}\n}}\n}}\
             .frame(height: 40)"
        ),
    }
}

fn written(random: &mut Random) -> String {
    let meta = random.of_these(&["", "meta structuralAnimation = 0.5\n"]);
    let count = 3 + random.below(6);
    let pieces: Vec<String> = (0..count).map(|n| piece(random, n)).collect();
    format!("{meta}{STATES}VStack(alignment: .leading, spacing: 0) {{\n{}\nSpacer()\n}}\n", pieces.join("\n"))
}

fn compiled(source: &str) -> Document {
    let libraries = Libraries::standard();
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    let source = format!("title \"T\"\n{source}");
    let mut document = compile(&source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document;
    for state in &mut document.state {
        if let Some(name) = state.name.strip_prefix("env_") {
            state.name = format!("env.{name}").into();
        }
    }
    document
}

struct Opened {
    view: View,
    logic: Arc<Logic>,
    document: Document,
    texts: Rc<RefCell<Texts>>,
}

impl Opened {
    fn new(document: &Document, around: &Around, width: f64) -> Opened {
        let texts = Rc::<RefCell<Texts>>::default();
        let logic = Arc::new(Logic::prepare(document));
        let app = Box::new(App(Rc::clone(&texts)));
        let mut view = View::drawn(Arc::clone(&logic), document.clone(), app, around.theme());
        view.resize(width, HEIGHT, 1.0);
        Opened { view, logic, document: document.clone(), texts }
    }

    fn surround(&mut self, around: &Around) {
        self.view.surround(around.theme());
        self.view.call_again();
    }

    fn reload(&mut self) {
        let app = Box::new(App(Rc::clone(&self.texts)));
        self.view.reload(Arc::clone(&self.logic), self.document.clone(), app);
    }

    fn close(self) {
        let Opened { view, texts, .. } = self;
        drop(view);
        let texts = texts.borrow();
        let kept: Vec<_> = texts.measured.difference(&texts.gone).collect();
        assert!(kept.is_empty(), "texts {kept:?} are never forgotten");
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Ordinary,
    Surrounded,
    Still,
}

struct Was {
    leaving: bool,
    parent: Option<u64>,
    runs: Vec<(u32, u64)>,
}

type Before = HashMap<u64, Was>;

fn started(run: &Running) -> (u32, u64) {
    (run.property, run.start.to_bits())
}

fn glides_of_the_parent(view: &View, entry: &Entry) -> impl Iterator<Item = Running> {
    let parent = view.drawing().unwrap().entries().get(entry.parent as usize).map(|p| p.item);
    let parent = parent.filter(|&p| view.layout().unwrap().right_to_left(p));
    let runs = parent.into_iter().flat_map(|p| view.animations().runs(p).to_vec());
    runs.filter(|r| r.property == FRAME && r.from[2] != r.to[2])
}

fn before(view: &View) -> Before {
    let drawing = view.drawing().unwrap();
    let entries = drawing.entries();
    let cancelled = |e: &Entry| {
        let starts: Vec<u64> = glides_of_the_parent(view, e).map(|r| r.start.to_bits()).collect();
        starts.into_iter().flat_map(|start| [FRAME, SHIFT, OFFSET].map(|p| (p, start)))
    };
    let was = |e: &Entry| Was {
        leaving: drawing.leaving(e),
        parent: entries.get(e.parent as usize).map(|p| p.id),
        runs: view.animations().runs(e.item).iter().map(started).chain(cancelled(e)).collect(),
    };
    entries.iter().map(|e| (e.id, was(e))).collect()
}

fn follows_an_edge(view: &View, entry: &Entry, run: &Running) -> bool {
    matches!(run.property, FRAME | SHIFT | OFFSET) && glides_of_the_parent(view, entry).next().is_some()
}

#[derive(Default)]
struct Counts {
    moved: usize,
    turned: usize,
    went_on: usize,
}

fn wrong_run(view: &View, entry: &Entry, was: Option<&Was>, run: &Running, step: Step, width: f64) -> Option<String> {
    let drawing = view.drawing().unwrap();
    if step == Step::Still {
        return Some("starts in an update that plays nothing".into());
    }
    let turns = was.is_some_and(|w| w.leaving) && !drawing.leaving(entry);
    if turns {
        return None;
    }
    if matches!(run.property, FADE | GROW | SHIFT) {
        return Some("comes or goes".into());
    }
    let own = drawing.animated(entry.item);
    let of_all = own.is_some_and(|a| a.curve.is_some());
    let of_colors = own.is_some_and(|a| a.colors.is_some()) && matches!(run.property, BACKGROUND | BORDER_COLOR);
    if !of_all && !of_colors {
        return Some("moves without a curve of its own".into());
    }
    let was_moving = was.is_some_and(|w| w.runs.iter().any(|r| r.0 == FRAME));
    let widest = if was_moving { WIDTHS[2] } else { width };
    if run.property == FRAME && (run.from[0] - run.to[0]).abs() > widest * 1.5 {
        return Some("flies in from outside the page".into());
    }
    None
}

fn wrong(
    view: &View,
    was: &Before,
    step: Step,
    around: &Around,
    width: f64,
    is_reloaded: bool,
    counts: &mut Counts,
) -> Option<String> {
    let drawing = view.drawing().unwrap();
    for entry in drawing.entries() {
        let old = was.get(&entry.id);
        let name = &drawing.look(entry).name;
        if drawing.leaving(entry) {
            if !old.is_some_and(|o| o.leaving) {
                return Some(format!("{name} {} starts to leave", entry.id));
            }
            counts.went_on += 1;
        }
        for run in view.animations().runs(entry.item).iter() {
            let is_old = old.is_some_and(|o| o.runs.contains(&started(run)));
            if is_old || follows_an_edge(view, entry, run) {
                continue;
            }
            if let Some(why) = wrong_run(view, entry, old, run, step, width) {
                return Some(format!("{name} {}: {why}: {run:?}", entry.id));
            }
            counts.moved += 1;
            counts.turned += usize::from(old.is_some_and(|o| o.leaving));
        }
        let blue = f64::from(around.card & 255) / 255.0;
        let mut tracks = view.animations().tracks(entry.item).iter().filter(|t| t.property == BACKGROUND);
        if !drawing.leaving(entry) && tracks.any(|t| (t.keys[0].value[3] - blue).abs() > 1e-9) {
            return Some(format!("the key frames of {name} {} have an old color", entry.id));
        }
    }
    if is_reloaded { None } else { wrongly_removed(view, was) }
}

fn wrongly_removed(view: &View, was: &Before) -> Option<String> {
    let drawing = view.drawing().unwrap();
    let entries = drawing.entries();
    let here: HashSet<u64> = entries.iter().map(|e| e.id).collect();
    let is_added =
        |id| drawing.changes().iter().any(|&(at, what)| entries[at as usize].id == id && what & CHANGE_ADDED != 0);
    let removed: HashSet<u64> = drawing.removed().iter().copied().collect();
    if removed.len() != drawing.removed().len() {
        return Some(format!("an item is removed twice: {:?}", drawing.removed()));
    }
    for id in &removed {
        if !was.contains_key(id) {
            return Some(format!("{id} is removed, but the app never had it"));
        }
        if here.contains(id) && !is_added(*id) {
            return Some(format!("{id} is removed, but it is still there"));
        }
    }
    for id in was.keys().filter(|id| !here.contains(id)) {
        let mut at = Some(*id);
        while let Some(above) = at.filter(|id| !removed.contains(id)) {
            at = was.get(&above).and_then(|w| w.parent);
        }
        if at.is_none() {
            return Some(format!("{id} is gone, and the app doesn't hear of it"));
        }
    }
    None
}

fn draws_a_forgotten_text(opened: &Opened) -> bool {
    let drawing = opened.view.drawing().unwrap();
    let texts = opened.texts.borrow();
    drawing.entries().iter().any(|e| match &drawing.look(e).content {
        Content::Text(text) => texts.gone.contains(&text.layout),
        _ => false,
    })
}

fn at_rest(view: &View) -> Vec<(Look, Rect)> {
    let (drawing, layout) = (view.drawing().unwrap(), view.layout().unwrap());
    let mut seen = Vec::new();
    let mut end_of_list = 0;
    for (at, entry) in (0u32..).zip(drawing.entries()) {
        let mut look = drawing.look(entry).clone();
        if let Content::Text(text) = &mut look.content {
            text.layout = 0;
        }
        let frame = layout.exact_frame(entry.item);
        if at < end_of_list && frame.y >= LIST {
            continue;
        }
        if look.kind != Kind::Text && at < end_of_list {
            continue;
        }
        if look.kind == Kind::Scroll {
            end_of_list = entry.end;
        }
        seen.push((look, frame));
    }
    seen
}

fn differs_from_a_new_one(opened: &mut Opened, around: &Around, width: f64, now: f64) -> Option<String> {
    for later in [50.0, 60.0] {
        opened.view.update(now + later);
    }
    if opened.view.drawing().unwrap().has_leaving() {
        return Some("something never leaves".into());
    }
    let mut fresh = Opened::new(&opened.document, around, width);
    fresh.view.update(now);
    for (slot, state) in opened.document.state.iter().enumerate() {
        if !state.name.starts_with("env.") {
            fresh.view.set(slot, opened.view.slots()[slot].clone());
        }
    }
    for later in [50.0, 60.0] {
        fresh.view.update(now + later);
    }
    let (old, new) = (at_rest(&opened.view), at_rest(&fresh.view));
    fresh.close();
    if old.len() != new.len() {
        return Some(format!("{} items at rest, and {} in a new view", old.len(), new.len()));
    }
    if let Some((old, new)) = old.iter().zip(&new).find(|(old, new)| old != new) {
        return Some(format!("at rest\n{old:?}\nand in a new view\n{new:?}"));
    }
    None
}

fn played(seed: u64, counts: &mut Counts) -> Option<String> {
    let mut random = Random::of(seed);
    let source = written(&mut random);
    let mut around = FIRST;
    let mut width = random.of_these(&WIDTHS);
    if random.one_in(3) {
        around.right_to_left = true;
    }
    let mut opened = Opened::new(&compiled(&source), &around, width);
    let mut now = 1.0;
    opened.view.update(now);
    let mut was = before(&opened.view);
    let mut story = format!("{width} wide, {around:?}");
    for _ in 0..14 {
        now += random.of_these(&[0.0, 0.05, 0.1, 0.3, 0.7, 4.0]);
        story += &format!("\n{now:.2}:");
        let (mut step, mut is_reloaded) = (Step::Ordinary, false);
        for _ in 0..=random.below(4) {
            match random.below(20) {
                0..=7 => {
                    around.change(&mut random);
                    opened.surround(&around);
                    story += &format!(" {around:?}");
                    if step == Step::Ordinary {
                        step = Step::Surrounded;
                    }
                }
                8..=15 => {
                    let event = random.of_these(&EVENTS);
                    opened.view.send(event, &[]);
                    story += &format!(" {event}");
                }
                16 | 17 => {
                    opened.view.measure(now);
                    story += " measure";
                }
                18 => {
                    let new = random.of_these(&WIDTHS);
                    opened.view.resize(new, HEIGHT, 1.0);
                    story += &format!(" resize {new}");
                    if new != width {
                        step = Step::Still;
                    }
                    width = new;
                }
                _ if random.one_in(2) => {
                    opened.view.locale();
                    story += " locale";
                    step = Step::Still;
                }
                _ => {
                    opened.reload();
                    story += " reload";
                    (step, is_reloaded) = (Step::Still, true);
                    was.clear();
                }
            }
        }
        opened.view.update(now);
        let what = match step {
            Step::Ordinary => None,
            _ => wrong(&opened.view, &was, step, &around, width, is_reloaded, counts),
        };
        let what = what.or_else(|| draws_a_forgotten_text(&opened).then(|| "a text on the page is forgotten".into()));
        if let Some(what) = what {
            return Some(format!("{what}\nafter {story}\n{source}"));
        }
        was = before(&opened.view);
    }
    let what = differs_from_a_new_one(&mut opened, &around, width, now);
    opened.close();
    what.map(|what| format!("{what}\nafter {story}\n{source}"))
}

fn setting(name: &str, otherwise: u64) -> u64 {
    std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(otherwise)
}

#[test]
fn random_environments_play_nothing_but_what_has_an_animation() {
    let first = setting("LOOM_SURROUNDED_SEED", 0);
    let rounds = setting("LOOM_SURROUNDED_ROUNDS", 400);
    let mut counts = Counts::default();
    for seed in first..first + rounds {
        if let Some(what) = played(seed, &mut counts) {
            panic!("seed {seed}: {what}");
        }
    }
    if rounds >= 400 {
        let Counts { moved, turned, went_on } = counts;
        assert!(moved > 100 && turned > 0 && went_on > 20, "{moved} moved, {turned} turned, {went_on} went on");
    }
}

const PULSE: &str = r#"VStack(alignment: .leading, spacing: 0) {
    Rect().frame(width: 5, height: 5).keyframes(background: [.card, .text], duration: 2, repeat: true).id("pulse")
    Spacer()
}
"#;

#[test]
fn key_frames_take_the_new_colors_also_with_another_size_in_the_same_update() {
    for width in [300.0, 400.0] {
        let mut opened = Opened::new(&compiled(PULSE), &FIRST, 300.0);
        opened.view.update(1.0);
        let dark = Around { card: CARDS[1], ..FIRST };
        opened.surround(&dark);
        opened.view.resize(width, HEIGHT, 1.0);
        opened.view.update(1.5);
        let was = before(&opened.view);
        let step = if width == 300.0 { Step::Surrounded } else { Step::Still };
        let what = wrong(&opened.view, &was, step, &dark, width, false, &mut Counts::default());
        assert_eq!(what, None, "{width} wide");
        opened.close();
    }
}

const OWN: &str = r#"VStack(alignment: .leading, spacing: 0) {
    Rect().frame(width: 10, height: 5).animation(duration: 1, curve: "linear").id("own")
    Spacer()
}
"#;

#[test]
fn a_page_that_turns_round_and_back_before_an_update_moves_nothing() {
    for measures in [false, true] {
        let mut opened = Opened::new(&compiled(OWN), &FIRST, 300.0);
        opened.view.update(1.0);
        for right_to_left in [true, false] {
            opened.surround(&Around { right_to_left, ..FIRST });
            if measures {
                opened.view.measure(2.0);
            }
        }
        opened.view.update(2.0);
        let view = &opened.view;
        let entries = view.drawing().unwrap().entries().iter();
        let runs: Vec<Running> = entries.flat_map(|e| view.animations().runs(e.item).to_vec()).collect();
        assert!(runs.is_empty(), "measures: {measures}, {runs:?}");
        opened.close();
    }
}
