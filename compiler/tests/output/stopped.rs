use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use loom_page::drawing::{Content, Look, Text};
use loom_page::faults::Fault;
use loom_page::host::{Format, Host, NoHost};
use loom_page::layout::TextSize;
use loom_page::look::Theme;
use loom_page::numbers::Counter;
use loom_page::view::{Logic, View};
use loom_page::{Document, LongList, Value};

use crate::shown::Shown;
use crate::written::{document, state};

#[derive(Clone, Default)]
struct App {
    told: Rc<RefCell<Vec<String>>>,
    fails: Rc<Cell<bool>>,
    asked: Rc<Cell<u32>>,
    refused: Rc<Cell<bool>>,
    read: Rc<RefCell<Vec<(u64, u64)>>>,
    bad: Rc<RefCell<Vec<u64>>>,
}

impl App {
    fn answered(&self) -> bool {
        self.asked.set(self.asked.get() + 1);
        self.refused.set(self.fails.get());
        !self.fails.get()
    }

    fn told(&self) -> Vec<String> {
        self.told.take()
    }
}

impl Host for App {
    fn subscribe(&mut self, _: u64, _: u32, args: &[Value]) -> Option<Value> {
        self.answered().then(|| Value::list(vec![args.first().cloned().unwrap_or(Value::Int(7))]))
    }

    fn unsubscribe(&mut self, _: u64) {}

    fn call(&mut self, _: u32, args: &[Value]) -> Value {
        if self.answered() { args.first().cloned().unwrap_or_default() } else { Value::Null }
    }

    fn string(&mut self, _: &str, _: &[Value]) -> Option<Rc<str>> {
        None
    }

    fn format(&mut self, _: Format, _: &[Value]) -> Option<Value> {
        None
    }

    fn locale(&mut self) {}

    fn read_rows(&mut self, _: u64, first: u64, count: u64) -> Vec<Value> {
        self.read.borrow_mut().push((first, count));
        if self.answered() { (first..first + count).map(|i| Value::Int(i as i64)).collect() } else { Vec::new() }
    }

    fn measure_text(&mut self, text: &Text, width: f64) -> TextSize {
        NoHost.measure_text(text, width)
    }

    fn measure(&mut self, _: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        None
    }

    fn fault(&mut self, fault: &Fault) {
        let Fault { kind, stops, line, details, .. } = fault;
        self.told.borrow_mut().push(format!("{kind:?} stops {stops:?} {line} {details}"));
    }

    fn refused(&mut self) -> Option<Rc<str>> {
        self.refused.take().then(|| "no database".into())
    }

    fn refused_rows(&mut self) -> Vec<(u64, Rc<str>)> {
        let Some(&(first, count)) = self.read.borrow().last() else { return Vec::new() };
        let bad = self.bad.borrow();
        let bad = bad.iter().filter(|&&row| (first..first + count).contains(&row));
        bad.map(|row| (row - first, format!("row {row}").into())).collect()
    }
}

fn without_places(source: &str) -> Document {
    let mut document = document(source);
    document.extra.as_mut().unwrap().places = Rc::default();
    document
}

fn port(document: Document, app: &App, given: &[(&str, Value)]) -> Shown {
    let logic = Arc::new(Logic::prepare(&document));
    let mut view = View::counted(Counter::default(), logic, document, Box::new(app.clone()), Theme::default());
    for (name, value) in given {
        let slot = view.slot(name).unwrap();
        view.give(slot, value.clone());
    }
    Shown::over(view, Rc::default(), Rc::default())
}

fn opened(source: &str) -> (Shown, App) {
    let app = App::default();
    (port(document(source), &app, &[]), app)
}

pub fn texts(page: &Shown) -> Vec<String> {
    let drawing = page.view.drawing().unwrap();
    let text = |content: &Content| match content {
        Content::Text(text) => Some(text.runs.iter().map(|run| &*run.text).collect()),
        _ => None,
    };
    drawing.entries().iter().filter_map(|entry| text(&drawing.look(entry).content)).collect()
}

fn list(values: impl IntoIterator<Item = i64>) -> Value {
    Value::list(values.into_iter().map(Value::Int).collect())
}

fn long(len: u64, version: u64) -> Value {
    Value::LongList(Rc::new(LongList { id: 1, len, version }))
}

#[test]
fn a_mistake_ends_its_action_and_keeps_what_it_changed_before() {
    for mistake in ["m = all[n + 7]", "all[n + 7] = 1", "save(all[n + 7])", "if all[n + 7] == 1 { m = 1 }"] {
        let source = format!(
            "component Main {{ state all = [1, 2] state n = 0 state m = 0
                Text(\"go\").onTap {{ n += 1; {mistake}; n += 10 }} Text(\"\\(n)\") }}"
        );
        let (mut page, app) = opened(&source);
        page.click("go");
        assert_eq!(texts(&page), ["go", "1"], "{mistake}");
        assert_eq!((page.did().as_str(), state(&page, "all")), ("", list([1, 2])), "{mistake}");
        let told = app.told();
        assert!(told.len() == 1 && told[0].starts_with("Index stops Action"), "{told:?}");
        assert!(told[0].ends_with("index 8, 2 items"), "{told:?}");
        page.click("go");
        assert_eq!((texts(&page), app.told()), (vec!["go".to_owned(), "2".to_owned()], vec![]), "{mistake}");
    }
}

#[test]
fn a_mistake_after_a_wait_in_a_timer_or_in_a_change_ends_only_that_action() {
    for (action, wait) in
        [("await sleep(1); n += 1; m = all[7]; n += 10", 2.0), ("after(1) { n += 1; m = all[7]; n += 10 }", 2.0)]
    {
        let source = format!(
            "component Main {{ state all = [1] state n = 0 state m = 0
                Text(\"go\").onTap {{ {action} }} Text(\"\\(n)\") }}"
        );
        let (mut page, app) = opened(&source);
        page.click("go");
        page.wait(wait);
        assert_eq!((texts(&page), app.told().len()), (vec!["go".to_owned(), "1".to_owned()], 1), "{action}");
        assert!(!page.view.needs_update());
        page.click("go");
        page.wait(wait);
        assert_eq!((state(&page, "n"), app.told().len()), (Value::Int(2), 0), "{action}");
    }
    let source = "component Main { state all: [int] = [] from rows() state n = 0 state m = 0
        on change(of: all) { n += 1; m = all[7]; n += 10 } Text(\"\\(n)\") }";
    let (page, app) = opened(source);
    assert_eq!((state(&page, "n"), app.told().len()), (Value::Int(1), 1));
}

#[test]
fn a_mistake_in_a_row_leaves_out_that_row_until_what_it_reads_changes() {
    for outside in ["VStack", "List"] {
        let source = format!(
            "component Main {{ state names = [10, 11, 12] state rows = [0, 1, 7, 2] state n = 0
                {outside} {{ for r in rows key r {{ HStack {{ Text(\"r\\(r)\") Text(\"\\(names[r])\") }}.frame(height: 20) }} }}
                Text(\"n\\(n)\") }}"
        );
        let (mut page, app) = opened(&source);
        assert_eq!(texts(&page), ["r0", "10", "r1", "11", "r2", "12", "n0"], "{outside}");
        assert_eq!(app.told(), ["Index stops Boundary 12 index 7, 3 items"]);
        let apart = |page: &Shown| page.place_of("r2").1 - page.place_of("r1").1;
        let before = apart(&page);
        page.set("n", Value::Int(1));
        page.set("names", list(10..14));
        assert_eq!(texts(&page), ["r0", "10", "r1", "11", "r2", "12", "n1"]);
        assert_eq!(app.told(), [""; 0], "it still fails there");
        page.set("names", list(10..18));
        assert_eq!(texts(&page), ["r0", "10", "r1", "11", "r7", "17", "r2", "12", "n1"]);
        assert!(apart(&page) > before);
        page.set("names", list(10..13));
        assert_eq!(texts(&page), ["r0", "10", "r1", "11", "r2", "12", "n1"]);
        assert_eq!(app.told(), ["Index stops Boundary 12 index 7, 3 items"], "it started and failed again");
        page.set("rows", list([0, 9, 1, 8]));
        assert_eq!(texts(&page), ["r0", "10", "r1", "11", "n1"]);
        assert_eq!(app.told().len(), 2, "each row tells its own");
        page.set("rows", list([0, 1]));
        assert_eq!((texts(&page).len(), app.told().len()), (5, 0));
    }
}

#[test]
fn a_mistake_in_a_key_leaves_out_its_row() {
    for outside in ["VStack", "List"] {
        let source = format!(
            "component Main {{ state ids = [5, 6, 7] state rows = [0, 9, 2]
                {outside} {{ for r in rows key ids[r] {{ Text(\"r\\(r)\") }} }} }}"
        );
        let (mut page, app) = opened(&source);
        assert_eq!(
            (texts(&page), app.told()),
            (vec!["r0".to_owned(), "r2".to_owned()], vec!["Index stops Boundary 12 index 9, 3 items".to_owned()]),
            "{outside}"
        );
        page.set("rows", list([2, 1, 9, 0]));
        assert_eq!(texts(&page), ["r2", "r1", "r0"], "{outside}");
        page.set("rows", list([2, 1, 0]));
        assert_eq!(texts(&page), ["r2", "r1", "r0"], "{outside}");
    }
}

#[test]
fn a_mistake_outside_a_row_stops_the_page_and_keeps_its_states() {
    let source = "component Main { state all = [1, 2] state i = 0 state n = 0
        VStack { Text(\"add\").onTap { n += 1 } Text(\"\\(all[i])\") Text(\"n\\(n)\") for r in all { Text(\"\\(r)\") } } }";
    let (mut page, app) = opened(source);
    page.click("add");
    let before = texts(&page);
    page.set("i", Value::Int(5));
    assert_eq!((texts(&page).len(), page.view.natural_size()), (0, (0.0, 0.0)));
    assert_eq!(app.told(), ["Index stops Boundary 12 index 5, 2 items"]);
    page.set("n", Value::Int(2));
    page.set("n", Value::Int(1));
    page.set("i", Value::Int(6));
    assert_eq!((texts(&page).len(), app.told().len()), (0, 0));
    assert!(!page.view.needs_update());
    page.set("i", Value::Int(0));
    assert_eq!(texts(&page), before);
    page.click("add");
    assert_eq!(state(&page, "n"), Value::Int(2));
}

#[test]
fn a_page_that_opens_with_a_mistake_starts_when_it_can() {
    let source = "component Main { state all: [int] = [] Text(\"\\(all[0])\") }";
    let (mut page, app) = opened(source);
    assert_eq!((texts(&page).len(), app.told().len()), (0, 1));
    page.set("all", list([4]));
    assert_eq!(texts(&page), ["4"]);
}

#[test]
fn a_first_value_with_a_mistake_stops_the_page_until_it_can_be_worked_out() {
    let source = "component Main(all: [int] = []) { state first = once(all[1]) state next = once(first + 1)
        Text(\"\\(first) \\(next)\") }";
    let (mut page, app) = opened(source);
    assert_eq!((texts(&page).len(), app.told().len()), (0, 1));
    page.set("all", list([4]));
    assert_eq!((texts(&page).len(), app.told().len()), (0, 0));
    page.set("all", list([4, 5]));
    assert_eq!((texts(&page), app.told().len()), (vec!["5 6".to_owned()], 0));
    page.set("all", list([]));
    assert_eq!(texts(&page), ["5 6"]);
}

const PLACE: &str = "extern source place(of: int) -> [int]
    component Main { state all = [1, 2] state i = 0 state at: [int] = [] from place(all[i])
        Text(\"\\(at.count()) \\(at.first() ?? 0)\") }";

#[test]
fn a_source_whose_argument_fails_stops_the_page() {
    let (mut page, app) = opened(PLACE);
    assert_eq!(texts(&page), ["1 1"]);
    page.set("i", Value::Int(2));
    assert_eq!((texts(&page).len(), app.told().len(), app.asked.get()), (0, 1, 1));
    page.set("i", Value::Int(1));
    assert_eq!((texts(&page), app.told().len(), app.asked.get()), (vec!["1 2".to_owned()], 0, 2));
}

#[test]
fn the_app_s_failure_stops_what_asked() {
    let source = "extern func look(at: int) -> int
        component Main { state rows = [1, 2] state n = 0 state m = 0
            Text(\"go\").onTap { n += 1; m = look(4); n += 10 }
            for r in rows key r { Text(\"r\\(look(r))\") } }";
    let app = App::default();
    app.fails.set(true);
    let mut page = port(without_places(source), &app, &[]);
    assert_eq!(texts(&page), ["go"]);
    assert_eq!(app.told(), ["App stops Boundary 0 no database"; 2], "without places too");
    page.click("go");
    page.click("go");
    assert_eq!((state(&page, "n"), app.told()), (Value::Int(2), vec!["App stops Action 0 no database".to_owned()]));
    app.fails.set(false);
    page.click("go");
    assert_eq!((state(&page, "n"), state(&page, "m")), (Value::Int(13), Value::Int(4)));
    page.set("n", Value::Int(1));
    assert_eq!(texts(&page), ["go"], "no row reads what changed");
    page.set("rows", list([3, 1]));
    assert_eq!(texts(&page), ["go", "r3", "r1"]);

    app.fails.set(true);
    port(document(source), &app, &[]);
    assert!(app.told().iter().all(|t| !t.contains(" 0 ")), "the place that asked is known");
}

#[test]
fn a_source_that_the_app_can_t_answer_stops_the_page_until_a_value_comes() {
    let app = App::default();
    app.fails.set(true);
    let mut page = port(document(PLACE), &app, &[]);
    assert_eq!((texts(&page).len(), app.told()), (0, vec!["App stops Boundary 0 no database".to_owned()]));
    page.set("all", list([1, 3]));
    assert_eq!((texts(&page).len(), app.asked.get(), app.told().len()), (0, 1, 0));
    page.deliver(list([8, 9]));
    assert_eq!(texts(&page), ["2 8"]);
}

#[test]
fn rows_that_the_app_can_t_read_are_left_out() {
    for outside in ["VStack", "List"] {
        let source = format!(
            "component Main(all: [int] = []) {{ VStack {{ Text(\"top\")
                {outside} {{ for r in all key r {{ Text(\"r\\(r)\").frame(height: 40) }} }} }} }}"
        );
        let app = App::default();
        app.fails.set(true);
        let mut page = port(document(&source), &app, &[("all", long(4, 1))]);
        assert_eq!(texts(&page), ["top"], "{outside}");
        assert_eq!(app.told().len(), app.read.take().len(), "one for each read");
        page.wait(1.0);
        assert_eq!(app.told().len(), 0);
        app.fails.set(false);
        if outside == "List" {
            page.view.rows_changed(1, &[(1, 2, 2)]).unwrap();
            page.update();
            assert_eq!(texts(&page), ["top", "r1", "r2"], "{outside}");
        }
        page.set("all", Value::LongList(Rc::new(LongList { id: 2, len: 4, version: 1 })));
        assert_eq!((texts(&page).len(), app.told().len()), (5, 0), "{outside}");
    }
}

#[test]
fn a_long_list_that_can_t_be_read_isn_t_read_to_its_end() {
    let source =
        "component Main(all: [int] = []) { List { for r in all key r { Text(\"r\\(r)\").frame(height: 40) } } }";
    let app = App::default();
    app.fails.set(true);
    let mut page = port(document(source), &app, &[("all", long(1_000_000, 1))]);
    for _ in 0..20 {
        page.wait(0.02);
    }
    let read: u64 = app.read.take().iter().map(|r| r.1).sum();
    assert!(read < 1000 && app.told().len() < 20, "{read} rows");
}

#[test]
fn a_call_too_deep_stops_where_the_file_has_a_place() {
    let source = "func deep(n: int) -> int = n == 0 ? 0 : 1 + deep(n - 1)
        component Main { state n = 3 Text(\"\\(deep(n))\") }";
    let (mut page, app) = opened(source);
    assert_eq!(texts(&page), ["3"]);
    page.set("n", Value::Int(100_000));
    let told = app.told();
    assert!(texts(&page).is_empty() && told.len() == 1 && told[0].starts_with("Recursion stops Boundary"), "{told:?}");
    page.set("n", Value::Int(4));
    assert_eq!(texts(&page), ["4"]);
}

#[test]
fn a_page_without_places_goes_on_in_a_port_too() {
    let source = "component Main { state all = [1] state n = 0 state m = 0
        Text(\"go\").onTap { m = all[4]; all[4] = 2; n += 1 } Text(\"\\(all[3])\") }";
    let app = App::default();
    let mut page = port(without_places(source), &app, &[]);
    page.click("go");
    assert_eq!((texts(&page).len(), state(&page, "n"), app.told().len()), (2, Value::Int(1), 0));
}

#[test]
fn and_and_or_ask_no_more_than_they_need() {
    let source = "component Main { state all = [1] state i = 5
        Text(\"\\(i < all.count() && all[i] == 1) \\(i >= all.count() || all[i] == 1)\") }";
    let app = App::default();
    let mut page = port(
        document(&source.replace("all[i] == 1", "look(all, i)").replace(
            "component Main",
            "func look(all: [int], i: int) -> bool = all[i] == 1
        component Main",
        )),
        &app,
        &[],
    );
    assert_eq!((texts(&page), app.told().len()), (vec!["false true".to_owned()], 0));
    page.set("i", Value::Int(0));
    assert_eq!(texts(&page), ["true true"]);
}

#[test]
fn a_row_that_is_left_out_is_placed_as_one_that_shows_nothing() {
    for outside in ["VStack", "List"] {
        let apart = |body: &str| {
            let source = format!(
                "component Main {{ state names = [10, 11] state rows = [0, 1]
                    {outside}(spacing: 10) {{ for r in rows key r {{ {body} }} }} }}"
            );
            let (mut page, _) = opened(&source);
            page.set("rows", list([0, 5, 6, 1]));
            assert_eq!(texts(&page), ["10", "11"], "{body}");
            let first = page.place_of("11").1 - page.place_of("10").1;
            page.set("rows", list([0, 5, 6, 7, 1]));
            [first, page.place_of("11").1 - page.place_of("10").1]
        };
        let left_out = apart("Text(\"\\(names[r])\").frame(height: 20)");
        assert_eq!(
            left_out,
            apart("if r < 2 { Text(\"\\(names[r])\").frame(height: 20) } if r < 0 { Text(\"never\") }"),
            "{outside}"
        );
        if outside == "VStack" {
            assert_eq!(left_out, [30.0, 30.0]);
        }
    }
}

#[test]
fn many_rows_that_fail_take_no_longer_each() {
    let source = "component Main { state names = [1] state n = 0
        VStack { for r in range(n) { Text(\"\\(names[r + 1])\") } } }";
    let once = |rows: i64| {
        let (mut page, app) = opened(source);
        let start = std::time::Instant::now();
        page.set("n", Value::Int(rows));
        let took = start.elapsed();
        assert_eq!((texts(&page).len(), app.told().len()), (0, rows as usize));
        took
    };
    let took = |rows: i64| (0..3).map(|_| once(rows)).min().unwrap();
    let (few, many) = (took(1_000), took(10_000));
    assert!(many < few * 60, "{few:?} {many:?}");
}

#[test]
fn a_page_that_is_reloaded_still_stops_and_tells_again() {
    let source = "component Main { state all = [1, 2] state i = 5 state m = 0
        Text(\"go\").onTap { m = all[7] } for r in all key r { Text(\"\\(all[r])\") } }";
    let (mut page, app) = opened(source);
    page.click("go");
    assert_eq!((texts(&page), app.told().len()), (vec!["go".to_owned(), "2".to_owned()], 2));
    let document = document(source);
    page.view.reload(Arc::new(Logic::prepare(&document)), document, Box::new(app.clone()));
    page.update();
    page.click("go");
    assert_eq!((texts(&page), app.told().len()), (vec!["go".to_owned(), "2".to_owned()], 2));
}

const NESTED: &str = "component Main {
    state names = [1, 2, 3] state outer = [0, 1] state inner = [0, 1] state ids = [5, 6, 7, 8] state at = 0
    OUTSIDE {
        Text(\"top \\(names[at])\").frame(height: 10)
        for o in outer key o {
            Text(\"o\\(o) \\(ids[o])\").frame(height: 10)
            for i in inner key ids[i] {
                let name = names[i]
                if name > 1 { Text(\"i\\(o).\\(i) \\(name) \\(names[o])\").frame(height: 10) }
                if name < 0 { Text(\"never\") }
            }
        }
        for i, n in inner { Text(\"n\\(n) \\(names[n]) \\(ids[i])\").frame(height: 10) }
    }
}";

#[test]
fn a_page_that_changed_shows_what_a_new_one_shows() {
    let rounds = std::env::var("LOOM_STOPPED_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(40);
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut below = |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) % n
    };
    for round in 0..rounds {
        let source = NESTED.replace("OUTSIDE", ["VStack", "List"][round % 2]);
        let document = document(&source);
        let app = App::default();
        let mut page = port(document.clone(), &app, &[]);
        for step in 0..30 {
            for _ in 0..1 + below(2) {
                let (name, value) = match below(5) {
                    0 => ("names", list((0..below(6)).map(|_| below(4) as i64))),
                    1 => ("ids", list((5..5 + below(6)).map(|i| i as i64))),
                    2 => ("at", Value::Int(below(4) as i64)),
                    n => {
                        let mut rows: Vec<i64> = (0..6).filter(|_| below(2) == 0).collect();
                        if below(2) == 0 {
                            rows.reverse();
                        }
                        (if n == 3 { "outer" } else { "inner" }, list(rows))
                    }
                };
                let slot = page.view.slot(name).unwrap();
                page.view.set(slot, value);
            }
            page.update();
            let states = ["names", "outer", "inner", "ids", "at"].map(|name| (name, state(&page, name)));
            let told = app.told();
            let new = port(document.clone(), &app, &states);
            assert_eq!(texts(&page), texts(&new), "round {round} step {step} {states:?}");
            let all = app.told();
            assert!(told.iter().all(|t| all.contains(t)), "round {round} step {step} {states:?} {told:?} {all:?}");
            assert!(told.len() <= all.len(), "round {round} step {step} {states:?} {told:?} {all:?}");
            page.update();
            assert_eq!(app.told(), [""; 0], "round {round} step {step}");
        }
    }
}

#[test]
fn a_page_that_opens_tells_only_what_is_still_wrong_when_it_shows() {
    let app = App::default();
    let given = document("component Main(all: [int] = []) { Text(\"\\(all[0])\") }");
    let page = port(given, &app, &[("all", list([4]))]);
    assert_eq!((texts(&page), app.told()), (vec!["4".to_owned()], vec![]));
    let answered = "extern source place(of: int) -> [int]
        component Main { state at: [int] = [] from place(3) Text(\"\\(at[0])\") }";
    let (page, app) = opened(answered);
    assert_eq!((texts(&page), app.told()), (vec!["3".to_owned()], vec![]));
}

#[test]
fn a_row_that_can_t_be_read_isn_t_worked_out() {
    for outside in ["VStack", "List"] {
        let source = format!(
            "extern func look(at: int) -> int
            component Main(all: [int] = []) {{ state names = [1]
                {outside} {{ for r in all key r {{ let own = look(r) if own > 1 {{ Text(\"\\(own) \\(names[r])\").sticky() }} else {{ Text(\"\\(own) \\(names[r])\") }} }} }} }}"
        );
        let app = App::default();
        app.fails.set(true);
        let mut page = port(document(&source), &app, &[("all", long(4, 1))]);
        for id in 2..6 {
            let reads = app.read.take().len();
            assert_eq!(app.asked.replace(0), reads as u32, "{outside}: only the rows are asked for");
            let told = app.told();
            assert!(told.len() <= reads, "{outside}: once for each read, {told:?}");
            assert!(id % 2 == 1 || !told.is_empty(), "{outside}");
            assert!(id % 2 == 0 || outside == "List" || told.is_empty(), "{outside}: it still fails, {told:?}");
            assert!(told.iter().all(|t| t == "App stops Boundary 0 no database"), "{outside} {told:?}");
            app.fails.set(id % 2 == 0);
            page.set("all", Value::LongList(Rc::new(LongList { id, len: 4, version: 1 })));
            if id % 2 == 1 {
                assert_eq!(texts(&page), ["0 1"], "{outside}");
                app.fails.set(true);
                app.told();
                app.read.take();
                app.asked.set(0);
                page.set("all", Value::LongList(Rc::new(LongList { id: id + 10, len: 4, version: 1 })));
            }
            assert!(texts(&page).is_empty());
        }
    }
}

#[test]
fn the_cause_is_told_and_not_what_follows_from_it() {
    let source = "component Main(all: [int] = [1]) { state names = [1, 2] state first = once(all[1])
        Text(\"\\(names[first - 1])\") }";
    let (_, app) = opened(source);
    let told = app.told();
    assert!(told.len() == 1 && told[0].ends_with("index 1, 1 item"), "{told:?}");
    let source = "extern source place(of: int) -> [int]
        component Main { state all = [1] state at: [int] = [] from place(all[1]) Text(\"\\(at[0])\") }";
    let (_, app) = opened(source);
    let told = app.told();
    assert!(told.len() == 1 && told[0].ends_with("index 1, 1 item"), "{told:?}");
}

#[test]
fn a_row_inside_one_that_is_left_out_tells_once_it_would_show() {
    let source = "component Main { state ids = [5] state names = [1] state outer = [1] state inner = [2]
        VStack { for o in outer key o { Text(\"\\(ids[o])\") for i in inner key i { Text(\"\\(names[i])\") } } } }";
    let (mut page, app) = opened(source);
    let first = app.told();
    assert!(first.len() == 1 && first[0].ends_with("index 1, 1 item"), "{first:?}");
    page.set("ids", list([5, 6]));
    let second = app.told();
    assert!(second.len() == 1 && second[0].ends_with("index 2, 1 item"), "{second:?}");
    assert_eq!(texts(&page), ["6"]);
    page.set("names", list([1, 2, 3]));
    assert_eq!((texts(&page), app.told()), (vec!["6".to_owned(), "3".to_owned()], vec![]));
}

#[test]
fn a_function_that_calls_itself_too_deep_through_a_closure_stops_the_page() {
    let source = "func deep(n: int) -> int = n == 0 ? 0 : 1 + range(1).map(x => deep(n - 1)).sum()
        component Main { state n = 3 Text(\"\\(deep(n))\") }";
    let (mut page, app) = opened(source);
    assert_eq!((texts(&page), app.told()), (vec!["3".to_owned()], vec![]));
    page.set("n", Value::Int(1000));
    let told = app.told();
    assert!(texts(&page).is_empty());
    assert!(told.len() == 1 && told[0].starts_with("Recursion stops Boundary"), "{told:?}");
    page.set("n", Value::Int(2));
    assert_eq!((texts(&page), app.told()), (vec!["2".to_owned()], vec![]));
}

const LONG: &str = "range(n).any(i => range(n).any(j => i + j < 0))";

#[test]
fn an_expression_that_runs_too_long_leaves_out_its_row_until_it_is_shorter() {
    let source = format!(
        "component Main {{ state rows = [2, 3] VStack {{ for n in rows key n {{ Text(\"\\(n) \\({LONG})\") }} }} }}"
    );
    let (mut page, app) = opened(&source);
    assert_eq!((texts(&page), app.told()), (vec!["2 false".to_owned(), "3 false".to_owned()], vec![]));
    page.set("rows", list([2, 5000, 3]));
    let told = app.told();
    assert_eq!(texts(&page), ["2 false", "3 false"]);
    assert!(told.len() == 1 && told[0].starts_with("Expression stops Boundary"), "{told:?}");
    assert!(told[0].ends_with("4000000 steps"), "{told:?}");
    page.set("rows", list([2, 4, 3]));
    assert_eq!((texts(&page).len(), app.told()), (3, vec![]));
}

#[test]
fn an_expression_that_runs_too_long_ends_its_action() {
    let source = format!(
        "component Main {{ state n = 5000 state m = 0 state is = false
            Text(\"go\").onTap {{ m += 1; is = {LONG}; m += 10 }} Text(\"\\(m)\") }}"
    );
    let (mut page, app) = opened(&source);
    page.click("go");
    let told = app.told();
    assert_eq!(texts(&page), ["go", "1"]);
    assert!(told.len() == 1 && told[0].starts_with("Expression stops Action"), "{told:?}");
}

#[test]
fn a_size_that_isn_t_a_number_leaves_out_its_row_until_it_is_one() {
    for (size, name) in [
        (".frame(width: w)", "width"),
        (".frame(minHeight: w)", "minHeight"),
        (".padding(w)", "padding"),
        (".padding(leading: w)", "paddingLeading"),
    ] {
        let source = format!(
            "component Main {{ state wide = [1.0, 2.0] state n = 0
                for w, i in wide key i {{ Text(\"r\\(i)\"){size} }} Text(\"n\\(n)\") }}"
        );
        let (mut page, app) = opened(&source);
        let wide = |second: f64| Value::list(vec![Value::Double(1.0), Value::Double(second)]);
        page.set("wide", wide(f64::NAN));
        assert_eq!(texts(&page), ["r0", "n0"], "{size}");
        let told = app.told();
        assert!(told.len() == 1 && told[0].starts_with("Number stops Boundary"), "{size} {told:?}");
        assert!(told[0].ends_with(name), "{size} {told:?}");
        page.set("n", Value::Int(1));
        assert_eq!((texts(&page), app.told()), (vec!["r0".to_owned(), "n1".to_owned()], vec![]), "{size}");
        page.set("wide", wide(3.0));
        assert_eq!((texts(&page).len(), app.told()), (3, vec![]), "{size}");
    }
}

#[test]
fn a_number_that_is_no_size_or_no_end_stops_nothing() {
    let source = "component Main { state w = 1.0 Text(\"a\").opacity(w) Text(\"b\").frame(width: w * 2.0).opacity(w) Text(\"\\(w)\") }";
    let (mut page, app) = opened(source);
    page.set("w", Value::Double(f64::INFINITY));
    assert_eq!((texts(&page).len(), app.told()), (3, vec![]));
}

#[test]
fn a_moved_row_stands_before_the_next_one_that_has_a_key() {
    for outside in ["VStack", "List"] {
        let source = format!(
            "component Main {{ state names = [10, 11, 12] state rows = [0, 7, 1, 2, 8]
                {outside} {{ for r in rows key names[r] {{ Text(\"r\\(r)\").id(\"\\(r)\") }}.onMove {{ e => save(e.key); save(e.before ?? 0) }} }} }}"
        );
        for (from, to, key, before) in
            [("0", 1, 10, 11), ("1", 1, 11, 12), ("2", 1, 12, 11), ("0", 3, 10, 0), ("0", 2, 10, 12), ("2", 0, 12, 10)]
        {
            let (mut page, app) = opened(&source);
            assert_eq!((texts(&page).len(), app.told().len()), (3, 2), "{outside}");
            page.view.move_row(from, to).unwrap();
            page.update();
            let did = format!("save[Int({key})]\nsave[Int({before})]\n");
            assert_eq!((page.did(), app.told()), (did, vec![]), "{outside} {from} to {to}");
        }
    }
}

#[test]
fn a_row_goes_back_when_the_one_after_it_can_t_be_read() {
    let source = "component Main(all: [int] = []) {
        List { for r in all key r { Text(\"r\\(r)\").id(\"\\(r)\").frame(height: 400) }.onMove { e => save(e.key); save(e.before ?? 0) } } }";
    for fails in [false, true] {
        let app = App::default();
        let mut page = port(document(source), &app, &[("all", long(4000, 1))]);
        let shown = texts(&page);
        app.fails.set(fails);
        page.view.move_row("0", 3000).unwrap();
        page.update();
        let did = if fails { "" } else { "save[Int(0)]\nsave[Int(3001)]\n" };
        let told = if fails { vec!["App stops Action 0 no database".to_owned()] } else { vec![] };
        assert_eq!((page.did().as_str(), app.told()), (did, told));
        app.fails.set(false);
        page.wait(1.0);
        assert_eq!(texts(&page), shown);
        page.view.move_row("0", 1).unwrap();
        page.update();
        assert_eq!(page.did(), "save[Int(0)]\nsave[Int(2)]\n", "a move after it works");
    }
}

#[test]
fn a_new_environment_asks_again_for_what_a_page_begins_with() {
    let first = "extern func look(at: int) -> int
        component Main { state n = 5 state a = once(look(4)) state b = once(a + 1) Text(\"\\(a) \\(b) \\(n)\") }";
    let argument = "extern func look(at: int) -> int extern source place(of: int) -> [int]
        component Main { state n = 5 state at: [int] = [] from place(look(4)) Text(\"\\(at[0]) 5 \\(n)\") }";
    let refused = "extern source place(of: int) -> [int]
        component Main { state n = 5 state at: [int] = [] from place(4) Text(\"\\(at[0]) 5 \\(n)\") }";
    for source in [first, argument, refused] {
        for changes in [View::call_again, View::locale] {
            let app = App::default();
            app.fails.set(true);
            let mut page = port(document(source), &app, &[]);
            assert_eq!((texts(&page).len(), app.told().len(), app.asked.replace(0)), (0, 1, 1), "{source}");
            page.set("n", Value::Int(6));
            assert_eq!((texts(&page).len(), app.asked.get()), (0, 0), "{source}");
            changes(&mut page.view);
            page.update();
            assert_eq!((texts(&page).len(), app.told().len(), app.asked.replace(0)), (0, 0, 1), "{source}");
            app.fails.set(false);
            changes(&mut page.view);
            page.update();
            assert_eq!((texts(&page), app.told()), (vec!["4 5 6".to_owned()], vec![]), "{source}");
            app.asked.set(0);
            changes(&mut page.view);
            page.update();
            assert_eq!((texts(&page), app.asked.get()), (vec!["4 5 6".to_owned()], 0), "{source}: it stays");
        }
    }
}

#[test]
fn a_size_is_found_beside_what_never_changes() {
    for (size, stops) in [
        (".frame(width: w + 1.0)", true),
        (".frame(height: 20).padding(w)", true),
        (".frame(width: n + 1.0).opacity(w * 1.0)", false),
    ] {
        let source = format!("component Main {{ state w = 1.0 state n = 1.0 Text(\"a\"){size} }}");
        let (mut page, app) = opened(&source);
        page.set("w", Value::Double(f64::NAN));
        assert_eq!((texts(&page).is_empty(), app.told().len()), (stops, usize::from(stops)), "{size}");
    }
}

#[test]
fn a_key_that_fails_without_a_row_stops_no_page() {
    for rows in ["[0, 1, 2]", "range(3)"] {
        let source =
            format!("component Main {{ state ids = [5, 6, 7] for r in {rows} key ids[r] {{ Text(\"\\(r)\") }} }}");
        let (mut page, app) = opened(&source);
        assert_eq!((texts(&page).len(), app.told()), (3, vec![]), "{rows}");
        page.set("ids", list([5, 6]));
        assert_eq!((texts(&page).len(), app.told().len()), (2, 1), "{rows}");
    }
}

#[test]
fn a_key_over_the_app_s_rows_starts_and_stops_its_row() {
    let source = "component Main(all: [int] = []) { state names = [1]
        List { for r in all key names[r] { Text(\"r\\(r)\").frame(height: 40) } } }";
    let app = App::default();
    let mut page = port(document(source), &app, &[("all", long(4, 1))]);
    assert_eq!((texts(&page).len(), app.told().len()), (1, 3));
    page.set("names", list([1, 2, 3, 4]));
    assert_eq!((texts(&page), app.told()), (["r0", "r1", "r2", "r3"].map(str::to_owned).to_vec(), vec![]));
    page.set("names", list([1, 2, 3]));
    assert_eq!((texts(&page).len(), app.told().len()), (3, 1));
}

#[test]
fn a_let_that_fails_is_told_before_what_reads_it() {
    let source = "component Main { state names = [0] state ids = [4] state rows = [0, 3]
        for r in rows key r { let a = names[r] Text(\"\\(ids[a])\") Text(\"\\(ids[a]) again\") } }";
    let (page, app) = opened(source);
    let told = app.told();
    assert_eq!(texts(&page).len(), 2);
    assert!(told.len() == 1 && told[0].ends_with("index 3, 1 item"), "{told:?}");
}

#[test]
fn each_source_that_the_app_can_t_answer_is_told_once_it_is_the_cause() {
    let source = "extern source place(of: int) -> [int]
        component Main { state n = 0 state a: [int] = [] from place(1) state b: [int] = [] from place(2)
            Text(\"\\(a[0]) \\(b[0]) \\(n)\") }";
    let app = App::default();
    app.fails.set(true);
    let mut page = port(document(source), &app, &[]);
    assert_eq!((texts(&page).len(), app.told().len()), (0, 1));
    page.deliver(list([8]));
    assert_eq!((texts(&page).len(), app.told().len()), (0, 1), "the other one");
    page.set("n", Value::Int(1));
    assert_eq!(app.told().len(), 0);
}

#[test]
fn a_move_looks_only_so_far_for_a_row_with_a_key() {
    let source = "component Main(all: [int] = []) { state names = [1, 2]
        List { for r in all key names[r] { Text(\"r\\(r)\").id(\"\\(r)\").frame(height: 400) }.onMove { e => save(e.key) } } }";
    let app = App::default();
    let mut page = port(document(source), &app, &[("all", long(1_000_000, 1))]);
    app.told();
    app.read.take();
    page.view.move_row("0", 1).unwrap();
    page.update();
    let read: u64 = app.read.take().iter().map(|r| r.1).sum();
    let told = app.told();
    assert!(read < 20_000, "{read} rows");
    assert_eq!(page.did(), "");
    assert!(told.iter().filter(|t| t.starts_with("Index stops Action")).count() == 1, "{told:?}");
}

#[test]
fn a_function_is_worked_out_or_named_at_every_depth() {
    let functions = "func final(n: int) -> int = [n, n + 1, n + 2].map(i => i * 2 + n * 3 + i * n).sum() + n * n + 7
        func plain(n: int) -> int = n == 0 ? final(n) : 1 + plain(n - 1)
        func looped(n: int) -> int = n == 0 ? final(n) : 1 + [n].map(i => looped(i - 1)).sum()
        func mixed(n: int) -> number = n == 0 ? mix(1.0, 3.0, 0.5) : 1 + mixed(n - 1)
        func valued(n: int) -> int = n == 0 ? [\"a\": n].values().sum() : 1 + valued(n - 1)
        func here(n: int) -> int = n == 0 ? twice(n * 3 + 1) : 1 + here(n - 1)
        func twice(n: int) -> int = n * n + n * n + n * n + n * n
        func spoken(n: int) -> int = [n, n + 1].map(i => l10n(\"k\") == \"z\" ? n * 9 : i * 2 + n * 3 + i * n).sum()
        let ready = spoken(4)
        func constant(n: int) -> int = n == 0 ? ready : 1 + constant(n - 1)";
    let of_the_page = "let step: (int) => int = n => final(n) + n
        func through(n: int) -> int = n == 0 ? step(n) : 1 + through(n - 1)";
    for name in ["plain", "looped", "mixed", "valued", "here", "through", "constant"] {
        let source = format!("{functions} component Main {{ state n = 0 {of_the_page} Text(\"\\({name}(n))\") }}");
        let (mut page, app) = opened(&source);
        let first: f64 = texts(&page)[0].parse().unwrap();
        let mut failed = 0;
        for n in 1..40 {
            page.set("n", Value::Int(n));
            let (shown, told) = (texts(&page), app.told());
            if shown.is_empty() {
                failed += 1;
                assert!(failed > 1 || told.len() == 1 && told[0].starts_with("Recursion"), "{name} {n} {told:?}");
            } else {
                assert_eq!((shown[0].parse(), failed), (Ok(first + n as f64), 0), "{name} {n}");
            }
        }
        assert!(failed > 0, "{name}");
    }
}

#[test]
fn a_let_that_is_read_twice_counts_where_it_stands() {
    let shown = |lets: &str, row: &str| {
        let (page, app) = opened(&format!(
            "component Main {{ state rows = [\"a\"]
            state n = 3
            {lets}
            VStack {{
                Text(\"up\")
                if n < rows.count() {{ Text({row}); Text({row}) }}
            }} }}"
        ));
        (texts(&page), app.told().len())
    };
    assert_eq!(shown("", "rows[n]"), (vec!["up".into()], 0));
    assert_eq!(shown("let row = rows[n]", "row"), (vec![], 1));
}

#[test]
fn a_parameter_that_an_action_reads_after_a_wait_counts_when_the_action_starts() {
    let told = |next: &str| {
        let source = format!(
            "type Row {{ id: int, n: int }}
            component Main {{ state rows = [Row(id: 1, n: 5)]
                VStack {{ for r, i in rows key r.id {{ Line(next: {next}, hasNext: i + 1 < rows.count()) }} }}
            }}
            component Line(next: Row?, hasNext: bool) {{
                Text(\"Go\").onTap {{ say(\"start\"); await pick(); if hasNext {{ save(next?.n ?? 0) }}; say(\"end\") }}
            }}"
        );
        let (mut page, app) = opened(&source);
        page.click("Go");
        (app.told().len(), page.did().contains("start"))
    };
    assert_eq!(told("rows[i + 1]"), (1, false));
    assert_eq!(told("rows.at(i + 1)"), (0, true));
}

#[test]
fn a_row_s_action_goes_on_after_a_wait_when_the_key_of_another_row_fails() {
    for key in ["names[r.at]", "r.name ?? names[r.at]", "r.isNamed ? \"b\" : named(names, r.at)"] {
        let source = format!(
            "type Row {{ name: string?, isNamed: bool, at: int }}
            func named(names: [string], at: int) -> string {{
                let one = names[at]
                return one + one + names[at] + one + one + names[at] + one
            }}
            component Main {{
                state names = [\"a\"]
                state all = [false, false]
                state rows = [Row(isNamed: false, at: 1), Row(isNamed: false, at: 0)]
                VStack {{
                    Text(\"\\(all[1])\")
                    for r, i in rows key {key} {{ Line($all[i]) }}
                }}
            }}
            component Line($isOn: bool) {{ Text(\"Go\").onTap {{ await pick(); isOn = true; say(\"end\") }} }}"
        );
        let (mut page, app) = opened(&source);
        assert_eq!(texts(&page), ["false", "Go"], "{key}");
        assert_eq!(app.told().len(), 1, "{key}");
        page.click("Go");
        page.answer(Ok(Value::Int(1)));
        assert_eq!(texts(&page), ["true", "Go"], "{key}");
        assert_eq!(app.told(), [""; 0], "{key}");
        assert!(page.did().contains("end"), "{key}");
    }
}

fn left_out(rows: impl IntoIterator<Item = u64>) -> Vec<String> {
    rows.into_iter().map(|row| format!("App stops Boundary 0 row {row}")).collect()
}

fn ids(page: &Shown) -> Vec<(String, u64)> {
    let ids = page.view.drawing().unwrap();
    let is_text = |entry: &&loom_page::drawing::Entry| matches!(ids.look(entry).content, Content::Text(_));
    texts(page).into_iter().zip(ids.entries().iter().filter(is_text).map(|entry| entry.id)).collect()
}

#[test]
fn a_row_that_the_app_can_t_read_leaves_the_others() {
    for outside in ["VStack", "List"] {
        for rows in ["for r in all key r", "for r, i in all key i", "for r in all"] {
            let source = format!(
                "component Main(all: [int] = [], n: int = 0) {{
                    {outside} {{ {rows} {{ Text(\"r\\(r)\").frame(height: 40) }} }} Text(\"n\\(n)\") }}"
            );
            for document in [document(&source), without_places(&source)] {
                let app = App::default();
                app.bad.replace(vec![1]);
                let mut page = port(document, &app, &[("all", long(4, 1))]);
                assert_eq!(texts(&page), ["r0", "r2", "r3", "n0"], "{outside} {rows}");
                assert_eq!(app.told(), left_out([1]), "{outside} {rows}");
                let before = ids(&page);
                page.set("n", Value::Int(1));
                page.wait(1.0);
                assert_eq!((texts(&page).len(), app.told()), (4, vec![]), "{outside} {rows}: told once");
                let read_again = |page: &mut Shown| {
                    page.view.rows_changed(1, &[(1, 1, 1)]).unwrap();
                    page.update();
                };
                read_again(&mut page);
                assert_eq!((texts(&page).len(), app.told()), (4, left_out([1])), "{outside} {rows}: it failed again");
                app.bad.take();
                read_again(&mut page);
                assert_eq!(texts(&page), ["r0", "r1", "r2", "r3", "n1"], "{outside} {rows}");
                let after = ids(&page);
                assert_eq!([&after[0], &after[2], &after[3]], [&before[0], &before[1], &before[2]], "{outside} {rows}");
            }
        }
    }
}

#[test]
fn each_of_many_rows_that_fail_is_told() {
    for outside in ["VStack", "List"] {
        let source = format!(
            "component Main(all: [int] = []) {{ {outside} {{ for r in all key r {{ Text(\"r\\(r)\").frame(height: 1) }} }} }}"
        );
        let app = App::default();
        app.bad.replace((0..600).filter(|row| row % 3 != 0).collect());
        let page = port(document(&source), &app, &[("all", long(600, 1))]);
        let shown = texts(&page).len();
        assert!(shown > 60 && texts(&page).iter().take(3).eq(["r0", "r3", "r6"]), "{outside} {shown}");
        let told = app.told();
        let mut once = told.clone();
        once.sort();
        once.dedup();
        assert!(once.len() == told.len() && told.len() > 100, "{outside} {}", told.len());
        assert!(outside == "List" || (shown, told.len()) == (200, 400), "{outside} {shown} {}", told.len());
    }
}

fn goes_like_the_page(page: &str, inside: &str, steps: &[(&str, i64)]) -> Vec<Vec<String>> {
    let shown = [page, inside].map(|source| {
        let (mut page, app) = opened(source);
        let mut shown = vec![(texts(&page), app.told())];
        for &(name, value) in steps {
            page.set(name, Value::Int(value));
            shown.push((texts(&page), app.told()));
        }
        shown
    });
    assert_eq!(shown[0], shown[1], "{inside}");
    shown[0].iter().map(|one| one.0.clone()).collect()
}

#[test]
fn a_first_value_that_fails_in_a_component_with_a_state_comes_back_as_on_a_page() {
    for (body, comes_back) in [
        ("state n = once([7, 8][at]) Text(\"n \\(n)\")", "n 8"),
        ("state a = once([7, 8][at]) state b = once(a * 2) Text(\"\\(a) \\(b)\")", "8 16"),
        (
            "state a = once([7, 8][at]) state b = once(\"x\\(a)\") state c = once(b + \"!\") Text(\"\\(b) \\(c)\")",
            "x8 x8!",
        ),
        ("state a = once([7, 8][at]) let b = a * 2 state c = 3 Text(\"\\(a) \\(b) \\(b) \\(c)\")", "8 16 16 3"),
        ("state o = once(at) state a = once([7, 8][at]) state b = once(at) Text(\"\\(o) \\(a) \\(b)\")", "5 8 1"),
    ] {
        let page = format!("component Main(at: int = 5) {{ {body} }}");
        let inside = format!(
            "component Part(at: int) {{ {body} }}
            component Main(at: int = 5) {{ VStack {{ Part(at: at) }} }}"
        );
        let shown = goes_like_the_page(&page, &inside, &[("at", 1), ("at", 0)]);
        assert_eq!(shown, [vec![], vec![comes_back.to_owned()], vec![comes_back.to_owned()]]);
    }
}

#[test]
fn a_row_that_fails_and_comes_back_keeps_the_states_of_the_others() {
    let source = "component Main(all: [int] = []) { state on: [int] = []
        List { for r in all key r { Text(\"r\\(r) \\(on.contains(r))\").frame(height: 40).onTap { on.append(r) } } } }";
    let app = App::default();
    let mut page = port(document(source), &app, &[("all", long(4, 1))]);
    let before = ids(&page);
    page.click("r2 false");
    app.bad.replace(vec![1]);
    page.view.rows_changed(1, &[(1, 1, 1)]).unwrap();
    page.update();
    assert_eq!(
        (texts(&page), app.told()),
        (["r0 false", "r2 true", "r3 false"].map(str::to_owned).to_vec(), left_out([1]))
    );
    let now = ids(&page);
    assert_eq!([now[0].1, now[1].1, now[2].1], [before[0].1, before[2].1, before[3].1]);
    app.bad.take();
    page.view.rows_changed(1, &[(1, 1, 1)]).unwrap();
    page.update();
    assert_eq!(texts(&page), ["r0 false", "r1 false", "r2 true", "r3 false"]);
}

#[test]
fn a_moved_row_stands_before_the_next_one_that_can_be_read() {
    let source = "component Main(all: [int] = []) {
        List { for r in all key r { Text(\"r\\(r)\").id(\"\\(r)\").frame(height: 400) }.onMove { e => save(e.key); save(e.before ?? 0) } } }";
    for (bad, to, before) in
        [(vec![2], 1, 3), (vec![3001], 3000, 3002), (vec![3001, 3002, 3003], 3000, 3004), (vec![3998, 3999], 3997, 0)]
    {
        let app = App::default();
        app.bad.replace(bad.clone());
        let mut page = port(document(source), &app, &[("all", long(4000, 1))]);
        app.told();
        page.view.move_row("0", to).unwrap();
        page.update();
        assert_eq!(page.did(), format!("save[Int(0)]\nsave[Int({before})]\n"), "{bad:?}");
        assert!(app.told().iter().all(|told| told.starts_with("App stops Boundary")), "{bad:?}");
    }
}

#[test]
fn a_state_from_what_failed_around_its_component_comes_back_too() {
    let part =
        "component Part(a: int) { state n = once(a) state m = once(n + 1) Text(\"\\(n) \\(m)\").onTap { n = 40 } }";
    let outer = "component Outer(a: int) { state n = once(a) VStack { Part(a: n) } }";
    for (views, first, back) in [
        ("Part(a: [7, 8][at])", vec![], vec!["8 9"]),
        ("Outer(a: [7, 8][at])", vec![], vec!["8 9"]),
        ("Text(\"\\(x) \\(x)\") Part(a: x)", vec![], vec!["8 8", "8 9"]),
        ("for r in [1, 9] key r { Part(a: r == 1 ? [7, 8][at] : r) }", vec!["9 10"], vec!["8 9", "9 10"]),
    ] {
        let (mut page, app) = opened(&format!(
            "{part}\n{outer}\ncomponent Main(at: int = 5) {{ let x = [7, 8][at]\n VStack {{ {views} }} }}"
        ));
        assert_eq!((texts(&page), app.told().len()), (first.iter().map(ToString::to_string).collect(), 1), "{views}");
        page.set("at", Value::Int(1));
        assert_eq!(texts(&page), back, "{views}");
        page.set("at", Value::Int(0));
        assert_eq!(texts(&page).last().map(String::as_str), back.last().copied(), "{views}");
        page.set("at", Value::Int(9));
        page.set("at", Value::Int(0));
        assert_eq!(texts(&page).last().map(String::as_str), back.last().copied(), "{views}");
        assert_eq!(app.told().len(), 1, "{views}");
    }
}

#[test]
fn a_read_that_fails_whole_is_told_once_for_all_its_rows() {
    let source = "component Main(all: [int] = []) { VStack { for r in all key r { Text(\"r\\(r)\") } } }";
    let app = App::default();
    app.fails.set(true);
    app.bad.replace(vec![1, 2]);
    let mut page = port(document(source), &app, &[("all", long(4, 1))]);
    assert_eq!((texts(&page).len(), app.told()), (0, vec!["App stops Boundary 0 no database".to_owned()]));
    app.fails.set(false);
    page.set("all", long(4, 2));
    assert_eq!((texts(&page), app.told()), (vec!["r0".to_owned(), "r3".to_owned()], left_out([1, 2])));
}

#[test]
fn a_state_in_a_row_that_the_app_can_t_read_yet_starts_from_the_row() {
    let app = App::default();
    app.fails.set(true);
    let source = "component Part(a: int) { state n = once(a) Text(\"\\(a) \\(n)\").frame(height: 40) }
        component Main(all: [int] = []) { List { for r in all key r { Part(a: r) } } }";
    let mut page = port(document(source), &app, &[("all", long(4, 1))]);
    assert!(texts(&page).is_empty());
    app.fails.set(false);
    page.view.rows_changed(1, &[(1, 2, 2)]).unwrap();
    page.update();
    assert_eq!(texts(&page), ["1 1", "2 2"]);
}
