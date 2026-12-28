use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::next;
use loom_page::drawing::{Content, Entry, Look, Text};
use loom_page::host::{Format, Host};
use loom_page::layout::TextSize;
use loom_page::look::Theme;
use loom_page::view::{Logic, View};
use loom_page::{Document, LongList, Record, Value};

type Rows = Rc<RefCell<Vec<(i64, String)>>>;

struct App {
    rows: Rows,
    asked: Rc<Cell<u64>>,
}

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

    fn read_rows(&mut self, _: u64, first: u64, count: u64) -> Vec<Value> {
        self.asked.set(self.asked.get() + 1);
        let rows = self.rows.borrow();
        let row = |(key, text): &(i64, String)| {
            Value::Record(Record::from_pairs(vec![
                (Rc::from("id"), Value::Int(*key)),
                (Rc::from("text"), Value::string(text)),
            ]))
        };
        rows.iter().skip(first as usize).take(count as usize).map(row).collect()
    }

    fn measure_text(&mut self, _: &Text, _: f64) -> TextSize {
        TextSize { width: 40.0, height: 20.0, baseline: 16.0, last_baseline: 16.0, lines: 1 }
    }

    fn measure(&mut self, _: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        None
    }
}

fn page(body: &str) -> Document {
    let source =
        format!("type Row {{ id: int, text: string }}\n\ncomponent Page(rows: [Row]? = nil) {{\n    {body}\n}}\n");
    let options = next::Options { component: Some("Page"), ..next::Options::default() };
    next::compile(&source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document
}

const LIST: &str = "List { for r in rows ?? [] key r.id { Text(r.text).frame(height: 40) } }";
const STACK: &str = "ScrollView { VStack { for r in rows ?? [] key r.id { Text(r.text).frame(height: 40) } } }";
const TWO_STACKS: &str = "ScrollView {
        VStack {
            VStack { for r in rows ?? [] key r.id { Text(r.text).frame(height: 40) } }
            VStack { for r in rows ?? [] key r.id { Text(r.text).frame(height: 40) } }
        }
    }";

#[derive(Clone, Copy, Debug)]
enum Step {
    Give(Option<usize>),
    GiveAgain,
    Clear,
    Add,
    Replace,
    Draw,
}

struct Class {
    view: View,
    rows: Rows,
    asked: Rc<Cell<u64>>,
    now: f64,
    is_optional: bool,
    has_rows: bool,
    made: usize,
    list: u64,
    size: u64,
    seen: u64,
    version: u64,
    drawn: Option<u64>,
}

impl Class {
    fn open(document: &Document, is_optional: bool) -> Class {
        let (rows, asked) = (Rows::default(), Rc::default());
        let app = Box::new(App { rows: Rc::clone(&rows), asked: Rc::clone(&asked) });
        let logic = Arc::new(Logic::prepare(document));
        let mut view = View::drawn(logic, document.clone(), app, Theme::default());
        view.resize(300.0, 400.0, 1.0);
        Class {
            view,
            rows,
            asked,
            now: 1000.0,
            is_optional,
            has_rows: false,
            made: 0,
            list: 1,
            size: 0,
            seen: 0,
            version: 0,
            drawn: None,
        }
    }

    fn row(&mut self, at: usize) -> (i64, String) {
        self.made += 1;
        (at as i64, format!("row {}", self.made))
    }

    fn told_asked(&mut self) {
        if self.seen != self.asked.get() {
            self.seen = self.asked.get();
            self.drawn = Some(self.version);
        }
    }

    fn edit(&mut self, first: u64, removed: u64, added: u64) {
        self.told_asked();
        if self.view.rows_changed(self.list, &[(first, removed, added)]).is_ok() {
            self.version += 1;
            self.set_apart();
        }
    }

    fn set_apart(&mut self) {
        if self.drawn == Some(self.version) && self.view.rows_changed(self.list, &[(0, 0, 0)]).is_ok() {
            self.version += 1;
        }
    }

    fn give(&mut self, is_replaced: bool) {
        let slot = self.view.slot("rows").unwrap();
        if self.is_optional && !self.has_rows {
            self.size = 0;
            self.view.give(slot, Value::Null);
            return;
        }
        self.told_asked();
        let is_changed = is_replaced || self.drawn != Some(self.version);
        let size = std::mem::replace(&mut self.size, self.rows.borrow().len() as u64);
        if size == 0 {
            self.list += 1 << 32;
            self.drawn = None;
        } else if is_replaced {
            self.edit(0, size, self.size);
        }
        let list = LongList { id: self.list, len: self.size, version: 0 };
        self.view.give(slot, Value::LongList(Rc::new(list)));
        self.version = 0;
        if is_changed {
            self.set_apart();
        }
    }

    fn step(&mut self, step: Step) {
        let count = self.rows.borrow().len();
        match step {
            Step::Give(to) => {
                let is_replaced = std::mem::replace(&mut self.has_rows, to.is_some());
                let rows = (0..to.unwrap_or(0)).map(|at| self.row(at)).collect();
                *self.rows.borrow_mut() = rows;
                self.give(is_replaced);
            }
            Step::GiveAgain => self.give(false),
            Step::Clear if self.has_rows => {
                self.rows.borrow_mut().clear();
                let size = std::mem::take(&mut self.size);
                self.edit(0, size, 0);
            }
            Step::Add if self.has_rows => {
                let row = self.row(count);
                self.rows.borrow_mut().push(row);
                self.size += 1;
                self.edit(count as u64, 0, 1);
            }
            Step::Replace if count > 0 => {
                let row = self.row(0);
                self.rows.borrow_mut()[0] = row;
                self.edit(0, 1, 1);
            }
            Step::Clear | Step::Add | Step::Replace => {}
            Step::Draw => {
                self.now += 1.0;
                self.view.update(self.now);
            }
        }
    }

    fn shown(&self) -> Vec<(u64, String)> {
        let drawing = self.view.drawing().unwrap();
        let texts = drawing.entries().iter().filter_map(|entry| match &drawing.look(entry).content {
            Content::Text(text) => Some((entry.id, text.runs.iter().map(|run| &*run.text).collect())),
            _ => None,
        });
        texts.collect()
    }
}

fn ways(steps: &[Step], count: u32) -> Vec<Vec<Step>> {
    let mut all = Vec::new();
    for code in 0..steps.len().pow(count) {
        let way: Vec<Step> = (0..count).map(|i| steps[code / steps.len().pow(i) % steps.len()]).collect();
        for drawn in 0..1u32 << (count - 1) {
            let and_drawn = |(i, step): (usize, &Step)| {
                let draw = (drawn & (1 << i) != 0).then_some(Step::Draw);
                [Some(*step), draw].into_iter().flatten()
            };
            all.push(way.iter().enumerate().flat_map(and_drawn).collect());
        }
    }
    all
}

#[test]
fn a_list_that_the_app_replaces_shows_its_own_rows_whatever_came_before() {
    let given = [None, Some(0), Some(2), Some(3), Some(5)].map(Step::Give);
    let changed = [None, Some(0), Some(2)].map(Step::Give);
    let mixed = [&changed[..], &[Step::GiveAgain, Step::Clear, Step::Add, Step::Replace]].concat();
    let ways: Vec<Vec<Step>> = (1..=3).flat_map(|count| [ways(&given, count), ways(&mixed, count)]).flatten().collect();
    for (body, times) in [(LIST, 1), (STACK, 1), (TWO_STACKS, 2)] {
        let document = page(body);
        for is_optional in [false, true] {
            for way in &ways {
                let mut class = Class::open(&document, is_optional);
                way.iter().chain([&Step::Draw, &Step::Draw]).for_each(|step| class.step(*step));
                let shown: Vec<String> = class.shown().into_iter().map(|row| row.1).collect();
                let rows: Vec<String> = class.rows.borrow().iter().map(|row| row.1.clone()).collect();
                assert_eq!(shown, vec![rows; times].concat(), "{body} optional {is_optional} {way:?}");
            }
        }
    }
}

#[test]
fn a_row_with_the_key_of_an_old_one_stays_the_same_row_where_the_list_was_scrolled_to() {
    for body in [LIST, STACK] {
        let document = page(body);
        for (from, to) in [(5, 5), (5, 8), (60, 60), (60, 90), (60, 45)] {
            for at in [0.0, 400.0] {
                let mut class = Class::open(&document, false);
                let draw = |class: &mut Class| [Step::Draw; 2].into_iter().for_each(|step| class.step(step));
                class.step(Step::Give(Some(from)));
                draw(&mut class);
                let drawing = class.view.drawing().unwrap();
                let is_scroll = |entry: &&Entry| matches!(drawing.look(entry).content, Content::Scroll(_));
                let scroll = drawing.entries().iter().find(is_scroll).unwrap().id;
                class.view.scrolled(scroll, at, at);
                draw(&mut class);
                let before = class.shown();
                let held = class.view.rows_held(class.list, 0);
                class.step(Step::Give(Some(to)));
                draw(&mut class);
                let after = class.shown();
                let stays = before.len().min(after.len());
                let ids = |rows: &[(u64, String)]| rows[..stays].iter().map(|row| row.0).collect::<Vec<_>>();
                assert_eq!(ids(&before), ids(&after), "{body} {from} {to} {at}");
                assert!(before.iter().zip(&after).all(|(before, after)| before.1 != after.1));
                if to >= from && before.len() < from {
                    assert_eq!(held, class.view.rows_held(class.list, 0), "{body} {from} {to} {at}");
                }
            }
        }
    }
}
