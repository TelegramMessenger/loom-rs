use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use loom_page::drawing::{Look, Text};
use loom_page::host::{Format, Host, NoHost, RowPlace};
use loom_page::layout::TextSize;
use loom_page::look::Theme;
use loom_page::numbers::Counter;
use loom_page::pointer::{DOWN, LEFT, MOVE, UP};
use loom_page::view::{Logic, View};
use loom_page::{LongList, Value};

use crate::shown::Shown;
use crate::written::document;

const ROWS: u64 = 50_000;
const FEW: u64 = 100;
const LISTS: [bool; 2] = [false, true];

#[derive(Clone, Default)]
struct App {
    rows: Rc<RefCell<Vec<i64>>>,
    read: Rc<Cell<u64>>,
    added_in_keys: Rc<Cell<i64>>,
}

impl Host for App {
    fn subscribe(&mut self, _: u64, _: u32, _: &[Value]) -> Option<Value> {
        None
    }

    fn unsubscribe(&mut self, _: u64) {}

    fn call(&mut self, _: u32, _: &[Value]) -> Value {
        given(self, true)
    }

    fn string(&mut self, _: &str, _: &[Value]) -> Option<Rc<str>> {
        None
    }

    fn format(&mut self, _: Format, _: &[Value]) -> Option<Value> {
        None
    }

    fn locale(&mut self) {}

    fn read_rows(&mut self, _: u64, first: u64, count: u64) -> Vec<Value> {
        self.read.set(self.read.get() + count);
        self.rows.borrow().iter().skip(first as usize).take(count as usize).map(|&row| Value::Int(row)).collect()
    }

    fn row_with_key(&mut self, _: u64, key: &Value) -> RowPlace {
        let place = self.rows.borrow().iter().position(|&row| Value::Int(row + self.added_in_keys.get()) == *key);
        place.map_or(RowPlace::Nowhere, |row| RowPlace::At(row as u64))
    }

    fn measure_text(&mut self, text: &Text, width: f64) -> TextSize {
        NoHost.measure_text(text, width)
    }

    fn measure(&mut self, _: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        None
    }
}

struct Opened {
    page: Shown,
    app: App,
    is_app_s: bool,
    prepared: u64,
}

fn given(app: &App, is_app_s: bool) -> Value {
    let rows = app.rows.borrow();
    if is_app_s {
        return Value::LongList(Rc::new(LongList { id: 1, len: rows.len() as u64, version: 1 }));
    }
    Value::list(rows.iter().map(|&row| Value::Int(row)).collect())
}

impl Opened {
    fn of(source: &str, rows: u64, is_app_s: bool) -> Opened {
        let document = document(source);
        let app = App::default();
        app.rows.replace((0..rows as i64).collect());
        let logic = Arc::new(Logic::prepare(&document));
        let theme = Theme { screen_reader: true, ..Theme::default() };
        let mut view = View::counted(Counter::default(), logic, document, Box::new(app.clone()), theme);
        for (name, value) in [("rows", given(&app, is_app_s)), ("more", Value::Int(0))] {
            view.give(view.slot(name).unwrap(), value);
        }
        view.resize(300.0, 300.0, 1.0);
        let page = Shown::sized(view, Rc::default(), Rc::default());
        Opened { page, app, is_app_s, prepared: 0 }
    }

    fn change(&mut self, first: usize, removed: usize, added: &[i64]) {
        self.app.rows.borrow_mut().splice(first..first + removed, added.iter().copied());
        if self.is_app_s {
            self.page.view.rows_changed(1, &[(first as u64, removed as u64, added.len() as u64)]).unwrap();
            self.page.update();
        } else {
            self.page.set("rows", given(&self.app, false));
        }
    }

    fn built(&self) -> usize {
        let items = self.page.view.items();
        let mut stack = vec![items.root()];
        let mut built = 0;
        while let Some(item) = stack.pop() {
            built += usize::from(items.is_row(item));
            stack.extend(items.children(item));
        }
        built
    }

    fn worked(&mut self) -> (u64, u64) {
        let prepared = self.page.view.items().prepared();
        let worked = prepared - std::mem::replace(&mut self.prepared, prepared);
        (worked, self.app.read.take())
    }

    fn is_like_a_new_one(&mut self) {
        let new = self.page.view.build_items();
        let kept = self.page.view.items();
        let mut stack = vec![(new.root(), kept.root())];
        while let Some((a, b)) = stack.pop() {
            let shown = [(&new, a), (kept, b)].map(|(items, item)| (items.node(item), items.values(item).to_vec()));
            assert_eq!(shown[0], shown[1]);
            assert_eq!(new.children(a).len(), kept.children(b).len());
            stack.extend(new.children(a).iter().copied().zip(kept.children(b).iter().copied()));
        }
    }

    fn said(&mut self) -> Vec<String> {
        self.page
            .view
            .spoken_from_nothing()
            .iter()
            .map(|one| format!("{:?} {} {} of {}", one.role, one.label, one.place, one.places))
            .collect()
    }
}

const ROW: &str = "Text(\"\\(r) \\(n) \\(more)\").frame(height: 20).onTap { n += 1 }";
const HEADED: &str =
    "if r % 100 == more { Text(\"head \\(r)\").frame(height: 20).accessibility(role: .heading).sticky() }
    else { Text(\"\\(r) \\(n)\").frame(height: 20).onTap { n += 1 } }";
const NAMED: &str = "Text(\"\\(r) \\(n)\").frame(height: 20).id(\"row\\(r + more)\").onTap { n += 1 }";
const NESTED: &str = "VStack { Text(\"\\(r) \\(n)\").frame(height: 20).onTap { n += 1 } Own(r: r + more) }";
const OWN: &str = "component Own(r: int) { state times = once(r) Text(\"own \\(times) \\(r)\").frame(height: 10).onTap { times += 1 } }";

fn inside_and_on_the_page(row: &str) -> [(String, String); 5] {
    let go = "Text(\"named\").frame(height: 20).onTap { scroll.to(\"row30000\", .start, animated: false) }";
    let named = if row == NAMED { go } else { "" };
    let main = |states: &str, views: &str| {
        format!(
            "component Main(rows: [int] = [], more: int = 0) {{ {states} VStack {{
                Text(\"far\").frame(height: 20).onTap {{ scroll.to(\"list\", row: 40000, .start, animated: false) }}
                {named}
                List {{ Text(\"above\") {views} }}.id(\"list\").grow() }} }}"
        )
    };
    let part = "component Part(more: int, rows: [int]) { state n = 0";
    let given = "Part(rows: rows, more: more)";
    let key = if row == NAMED { "r + more" } else { "r" };
    let all = format!("for r in rows key {key} {{ {row} }}");
    let kept = format!("for r in kept key {key} {{ {row} }}");
    let page = format!("{OWN} {}", main("state n = 0", &all));
    [
        (format!("{OWN} {part} {all} }} {}", main("", given)), page.clone()),
        (format!("{OWN} {part} state kept = once(rows) {kept} }} {}", main("", given)), page.clone()),
        (format!("{OWN} {part} let kept = rows {kept} }} {}", main("", given)), page.clone()),
        (
            format!(
                "{OWN} {part} {all} }} component Around(by: int, all: [int]) {{ state m = 0 Part(rows: all, more: by + m) }} {}",
                main("", "Around(all: rows, by: more)")
            ),
            page.clone(),
        ),
        (format!("{OWN} {part} if more < 1000 {{ {all} }} }} {}", main("", given)), page),
    ]
}

fn is_kept(source: &str) -> bool {
    source.contains("state kept")
}

#[test]
fn a_list_of_a_component_with_a_state_builds_the_rows_near_the_screen() {
    for is_app_s in LISTS {
        for row in [ROW, HEADED, NAMED, NESTED] {
            for (inside, page) in inside_and_on_the_page(row) {
                let mut both = [&inside, &page].map(|source| Opened::of(source, ROWS, is_app_s));
                let mut step = |name: &str, change: &dyn Fn(&mut Opened)| {
                    let [ours, page] = both.each_mut().map(|one| {
                        change(one);
                        let worked = one.worked();
                        one.is_like_a_new_one();
                        one.worked();
                        (one.page.texts(), one.built(), one.said(), worked)
                    });
                    assert_eq!((&ours.0, ours.1, &ours.2), (&page.0, page.1, &page.2), "{name}\n{inside}");
                    assert!(ours.0.len() > 5, "{name}: {:?}\n{inside}", ours.0);
                    let (prepared, read) = ours.3;
                    let limit = if row == HEADED { 12 * FEW } else { 2 * FEW };
                    assert!(ours.1 < FEW as usize && prepared < 2 * FEW, "{name}: {prepared} rows\n{inside}");
                    assert!(read <= limit + page.3.1, "{name}: {read} rows read, not {}\n{inside}", page.3.1);
                };
                step("opens", &|_| {});
                step("scrolls", &|one| one.page.scroll(2000.0));
                step("scrolls far", &|one| one.page.scroll(500_000.0));
                step("scrolls back", &|one| one.page.scroll(0.0));
                step("changes its state", &|one| one.page.click(if row == ROW { "1 0 0" } else { "1 0" }));
                step("changes a parameter", &|one| {
                    one.app.added_in_keys.set(if row == NAMED { 3 } else { 0 });
                    one.page.set("more", Value::Int(3));
                });
                if is_app_s || !is_kept(&inside) {
                    step("gets a row", &|one| one.change(2, 0, &[70_001]));
                    step("loses rows", &|one| one.change(0, 3, &[]));
                    step("gets rows above", &|one| {
                        one.page.scroll(4000.0);
                        one.change(1, 0, &[70_002, 70_003, 70_004]);
                    });
                    step("changes far away", &|one| one.change(45_000, 10, &[70_005]));
                }
                step("goes to a row", &|one| {
                    one.page.click("far");
                    let shown = one.page.texts();
                    assert!(
                        shown.iter().any(|text| text.contains("4000") || text.contains("39997")),
                        "{shown:?}\n{inside}"
                    );
                });
                if row == NAMED {
                    step("goes to a name", &|one| one.page.click("named"));
                }
            }
        }
    }
}

#[test]
fn rows_with_a_state_of_their_own_are_built_near_the_screen() {
    let source = "component Row(r: int) { state n = 0 Text(\"\\(r) \\(n)\").frame(height: 20).onTap { n += 1 } }
        component Main(rows: [int] = [], more: int = 0) { List { for r in rows key r { Row(r: r + more) } } }";
    for is_app_s in LISTS {
        let mut one = Opened::of(source, ROWS, is_app_s);
        let mut step = |name: &str, change: &dyn Fn(&mut Opened)| {
            change(&mut one);
            let (built, (prepared, read)) = (one.built() as u64, one.worked());
            assert!(built < FEW && prepared < 2 * FEW && read < 2 * FEW, "{name}: {built}, {prepared}, {read}");
        };
        step("opens", &|_| {});
        step("scrolls", &|one| one.page.scroll(400_000.0));
        step("scrolls back", &|one| one.page.scroll(0.0));
        step("changes its state", &|one| one.page.click("1 0"));
        step("changes a parameter", &|one| one.page.set("more", Value::Int(1)));
        step("gets a row", &|one| one.change(1, 0, &[70_001]));
    }
}

#[test]
fn a_long_list_in_a_component_s_state_follows_the_app_where_it_isnt_shown_too() {
    let part = "component Part(rows: [int]) { state kept = once(rows) state shows = false
        Text(\"\\(kept.count())\").frame(height: 20).onTap { shows = !shows } if shows { for r in kept key r { Text(\"r\\(r)\").frame(height: 20) } } }";
    let main =
        "component Main(rows: [int] = [], more: int = 0) { List { if more < 5 { Part(rows: rows) } Part(rows: []) } }";
    let mut one = Opened::of(&format!("{part} {main}"), 5, true);
    assert_eq!(one.page.texts(), ["5", "0"]);
    one.change(0, 2, &[]);
    assert_eq!(one.page.texts(), ["3", "0"]);
    one.page.click("3");
    assert_eq!(one.page.texts(), ["3", "r2", "r3", "r4", "0"]);
    one.change(1, 0, &[9]);
    assert_eq!(one.page.texts(), ["4", "r2", "r9", "r3", "r4", "0"]);
    one.page.set("rows", Value::list(vec![]));
    one.change(0, 1, &[]);
    assert_eq!(one.page.texts(), ["3", "r9", "r3", "r4", "0"]);
    one.page.click("3");
    one.change(0, 0, &[1, 2]);
    assert_eq!(one.page.texts(), ["5", "0"]);
    one.page.set("more", Value::Int(7));
    assert!(one.page.view.rows_changed(1, &[(0, 1, 0)]).is_err());
}

struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 33) as usize % n
    }

    fn rows(&mut self, rows: &str, depth: usize) -> String {
        let row = [
            "Text(\"\\(r) \\(n)\").frame(height: 20).onTap { n += 1 }",
            "VStack { Text(\"\\(r)\").frame(height: 20) if r % 3 < more { Text(\"more \\(n)\") } }",
            "Own(r: r + more)",
            "if r % 7 == more { Text(\"head \\(r)\").frame(height: 24).accessibility(role: .heading).sticky() }
                else { Text(\"\\(r)\").frame(height: 20) }",
            "for k in [1, 2] key k { Text(\"\\(r) \\(k + more)\").frame(height: 20) }",
        ][self.below(5)];
        let all = format!("for r in {rows} key r {{ {row} }}");
        match self.below(if depth < 2 { 6 } else { 4 }) {
            0 => format!("if more < 6 {{ {all} }} else {{ Text(\"none\") }}"),
            1 => format!("Text(\"above \\(n)\") {all}"),
            2 => format!("{} Text(\"below\")", self.rows(rows, depth + 1)),
            4 => format!("{} {}", self.rows(rows, depth + 1), self.rows(rows, depth + 1)),
            _ => all,
        }
    }

    fn twins(&mut self) -> [String; 2] {
        let given = ["rows", "rows.filter(r => r % 2 == more % 2)", "rows.map(r => r + more)"];
        let depth = 1 + self.below(3);
        let mut text = format!("{OWN}\n");
        for k in 0..depth {
            let kept = ["", "let kept = rows", "let kept = rows.filter(r => r % 5 != n)"][self.below(3)];
            let rows = if kept.is_empty() { "rows" } else { "kept" };
            let views = if k == 0 {
                self.rows(rows, 0)
            } else {
                format!("Text(\"in {k}\") Part{}(rows: {rows}, more: more, n: $n)", k - 1)
            };
            let views = views.replace("$n", "n");
            text += &format!("component Part{k}(n: int, more: int, rows: [int]) {{ OWNED {kept} {views} }}\n");
        }
        let given = given[self.below(3)];
        let part = depth - 1;
        text += &format!(
            "component Main(rows: [int] = [], more: int = 0, n: int = 0) {{
                List {{ Text(\"top\") Part{part}(rows: {given}, more: more, n: n) }} }}"
        );
        let text = text.replace(".onTap { n += 1 }", "");
        [text.replace("OWNED", "state own = 0"), text.replace("OWNED", "")]
    }
}

#[test]
fn random_lists_in_components_build_only_the_rows_near_the_screen() {
    let rounds = std::env::var("LOOM_LISTED_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(60);
    let seed = std::env::var("LOOM_LISTED_SEED").ok().and_then(|n| n.parse().ok()).unwrap_or(0x9E37_79B9_7F4A_7C15);
    let mut random = Random(seed);
    let mut most = 0;
    for round in 0..rounds {
        let twins = random.twins();
        let is_app_s = twins[0].contains("rows: rows, more: more, n: n) } }") && random.below(2) == 0;
        let is_app_s = is_app_s && !twins[0].contains("rows.");
        let mut pages = twins.each_ref().map(|source| Opened::of(source, 2000, is_app_s));
        let mut next = 10_000;
        for step in 0..12 {
            let (what, n, to) = (random.below(6), random.below(9) as i64, random.below(40_000) as f64);
            let len = pages[0].app.rows.borrow().len();
            let first = random.below(len);
            let removed = random.below(5).min(len - first);
            let added: Vec<i64> = (0..random.below(5) as i64).map(|k| next + k).collect();
            next += 5;
            let [ours, page] = pages.each_mut().map(|one| {
                match what {
                    0 | 1 => one.page.scroll(to / if step % 2 == 0 { 1.0 } else { 100.0 }),
                    2 => one.page.set("more", Value::Int(n)),
                    3 => one.page.set("n", Value::Int(n)),
                    _ => one.change(first, removed, &added),
                }
                (one.page.texts(), one.built(), one.said(), one.worked().0)
            });
            let told = format!("round {round}, step {step}, {what} {n} {to} {first} {removed}\n{}", twins[0]);
            assert_eq!((&ours.0, ours.1, &ours.2), (&page.0, page.1, &page.2), "{told}");
            assert!(ours.1 < 4 * FEW as usize && ours.3 < 12 * FEW, "{} built, {} prepared, {told}", ours.1, ours.3);
            most = most.max(ours.1);
        }
    }
    assert!(most > 10, "only {most} rows");
}

#[test]
fn a_long_list_that_a_call_gives_a_component_follows_the_app_too() {
    let views = "Text(\"\\(all.count())\").frame(height: 20).onTap { shows = !shows }
        if shows { for r in all key r { Text(\"r\\(r)\").frame(height: 20) } }";
    let main = |view: &str| format!("component Main(rows: [int] = [], more: int = 0) {{ List {{ {view} }} }}");
    for source in [
        format!("component Part {{ state shows = true let all = chats() {views} }} {}", main("Part()")),
        format!("component Part(all: [int]) {{ state shows = true {views} }} {}", main("Part(all: chats())")),
        format!(
            "func some(n: int) -> [int] {{ return chats() }} component Part(n: int) {{ state shows = true let all = some(n) {views} }} {}",
            main("Part(n: more)")
        ),
    ] {
        let mut one = Opened::of(&format!("extern func chats() -> [int]\n{source}"), 3, true);
        one.page.set("rows", Value::list(vec![]));
        assert_eq!(one.page.texts(), ["3", "r0", "r1", "r2"], "{source}");
        one.change(1, 0, &[9]);
        assert_eq!(one.page.texts(), ["4", "r0", "r9", "r1", "r2"], "{source}");
        one.page.click("4");
        one.change(0, 1, &[]);
        assert_eq!(one.page.texts(), ["3"], "{source}");
        one.page.click("3");
        assert_eq!(one.page.texts(), ["3", "r9", "r1", "r2"], "{source}");
    }
}

#[test]
fn a_component_s_long_list_follows_the_app_as_a_page_s_does_while_another_list_is_dragged() {
    let rows = "for r in rows key r { Text(\"r\\(r)\").frame(height: 20) }";
    let source = |views: &str| {
        format!(
            "component Part(rows: [int]) {{ state n = 0 {rows} }}
            component Main(rows: [int] = [], more: int = 0) {{ HStack(spacing: 0) {{
                List {{ for r in rows key r {{ Text(\"\\(r)\").frame(height: 20) }}.onMove {{ }} }}.grow()
                List {{ {views} }}.grow() }} }}"
        )
    };
    let sources = [source("Part(rows: rows)"), source(rows)];
    for held in [0, 2, 5] {
        for by in [-45.0, 45.0, 85.0] {
            for (first, removed, added) in [(0, 0, vec![90]), (3, 1, vec![91, 92]), (1, 2, vec![]), (6, 1, vec![93])] {
                let [in_part, on_page] = [0, 1].map(|k| {
                    let mut one = Opened::of(&sources[k], 8, true);
                    let (x, y) = one.page.place_of(&held.to_string());
                    one.page.at(MOVE, 0, x, y);
                    one.page.at(DOWN, LEFT, x, y);
                    one.page.at(MOVE, LEFT, x, y + by / 2.0);
                    one.page.at(MOVE, LEFT, x, y + by);
                    one.change(first, removed, &added);
                    let moving = one.page.texts();
                    one.page.at(UP, LEFT, x, y + by);
                    (moving, one.page.texts())
                });
                assert_eq!(in_part, on_page, "{held} by {by}, {first} {removed} {added:?}");
            }
        }
    }
}
