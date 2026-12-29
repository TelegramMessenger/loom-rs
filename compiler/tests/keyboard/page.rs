use std::cell::{Cell, RefCell};
use std::fs;
use std::mem;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use loom_compiler::dump::value;
use loom_compiler::libraries::{Libraries, Library};
use loom_compiler::{Options, compile, next};
use loom_page::drawing::{Content, ControlKind, IS_DISABLED, IS_FOCUSED, Look, Text};
use loom_page::host::{Format, Host};
use loom_page::keys::{Key, Taken};
use loom_page::layout::{Rect, TextSize};
use loom_page::look::Theme;
use loom_page::pointer::{ALT, COMMAND, CONTROL, FOCUSES, SHIFT};
use loom_page::view::{Event, Logic, To, View, WHOLE};
use loom_page::{Document, LongList, Value};

use crate::older;
use crate::spoken::Mirror;

#[derive(Clone, Default)]
struct Rows {
    given: Rc<RefCell<Option<Vec<i64>>>>,
    finds_links: Rc<Cell<bool>>,
    before_names: Rc<RefCell<Option<&'static str>>>,
    asked: Rc<Cell<u64>>,
}

impl Host for Rows {
    fn subscribe(&mut self, _: u64, _: u32, _: &[Value]) -> Option<Value> {
        None
    }

    fn unsubscribe(&mut self, _: u64) {}

    fn call(&mut self, _: u32, _: &[Value]) -> Value {
        Value::Null
    }

    fn string(&mut self, key: &str, _: &[Value]) -> Option<Rc<str>> {
        self.asked.set(self.asked.get() + 1);
        self.before_names.borrow().map(|before| format!("{before}{key}").into())
    }

    fn format(&mut self, _: Format, _: &[Value]) -> Option<Value> {
        None
    }

    fn locale(&mut self) {}

    fn read_rows(&mut self, _: u64, first: u64, count: u64) -> Vec<Value> {
        if let Some(rows) = &*self.given.borrow() {
            let end = rows.len().min((first + count) as usize);
            return rows[end.min(first as usize)..end].iter().map(|&r| Value::Int(r)).collect();
        }
        (first..first + count).map(|r| Value::Int(r as i64)).collect()
    }

    fn measure_text(&mut self, text: &Text, _: f64) -> TextSize {
        let length: usize = text.runs.iter().map(|r| r.text.chars().count()).sum();
        TextSize { width: length as f64 * 8.0, height: 19.2, baseline: 16.0, last_baseline: 16.0, lines: 1 }
    }

    fn text_at(&mut self, text: &Text, within: Rect, _: (f64, f64), point: (f64, f64)) -> Option<u32> {
        if !self.finds_links.get() {
            return None;
        }
        let mut end = within.x;
        let at = text.runs.iter().position(|run| {
            end += run.text.chars().count() as f64 * 8.0;
            point.0 < end
        });
        at.map(|at| at as u32)
    }

    fn measure(&mut self, look: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        matches!(look.content, Content::Field(_)).then_some((100.0, 22.0))
    }
}

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

pub struct Page {
    pub view: View,
    pub now: f64,
    pub keyboard: u64,
    pub moved: Vec<(String, Vec<Value>)>,
    given: Rows,
    log: Vec<String>,
    mirror: Mirror,
}

fn compiled(source: &str) -> Document {
    if source.contains("component Page") {
        let options = next::Options { component: Some("Page"), ..next::Options::default() };
        return next::compile(source, &options).unwrap_or_else(|e| panic!("{e}\n{source}")).document;
    }
    if let Ok(document) = older::page("keyboard", source) {
        return document;
    }
    let mut libraries = Libraries::standard();
    let ui = fs::read_to_string(root().join("tests/compiler/libraries/ui.json")).unwrap();
    libraries.declare(Library::from_json(&ui).unwrap());
    let options =
        Options { prelude: None, libraries: &libraries, resolver: None, source_id: None, lints: false, pixels: false };
    compile(source, &options).unwrap_or_else(|e| panic!("{e:?}")).document
}

impl Page {
    pub fn open(source: &str, size: (f64, f64)) -> Page {
        Page::open_with(source, size, |_| {})
    }

    pub fn open_quiet(source: &str, size: (f64, f64)) -> Page {
        Page::open_as(source, size, false, |_| {})
    }

    pub fn open_with(source: &str, size: (f64, f64), before: impl Fn(&mut View)) -> Page {
        Page::open_as(source, size, true, before)
    }

    pub fn reload(&mut self, source: &str) {
        let document = compiled(source);
        self.view.reload(Arc::new(Logic::prepare(&document)), document, Box::new(self.given.clone()));
        self.mirror = Mirror::default();
        self.update();
    }

    fn open_as(source: &str, size: (f64, f64), screen_reader: bool, before: impl Fn(&mut View)) -> Page {
        let document = compiled(source);
        let given = Rows::default();
        let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(given.clone()));
        before(&mut view);
        view.set_theme(Theme { screen_reader, ..Theme::default() });
        view.resize(size.0, size.1, 1.0);
        let mut page =
            Page { view, now: 10.0, keyboard: 0, moved: Vec::new(), given, log: Vec::new(), mirror: Mirror::default() };
        page.update();
        page
    }

    pub fn step(&mut self) {
        self.view.update(self.now);
        self.mirror.follow(&mut self.view);
    }

    pub fn update(&mut self) {
        for _ in 0..16 {
            self.events();
            self.step();
            self.events();
            if !self.view.needs_update() {
                return;
            }
        }
        panic!("the page never rests");
    }

    fn events(&mut self) {
        while let Some(event) = self.view.next_event() {
            match event {
                Event::Call { function, args } => {
                    let name = self.view.document().functions[function as usize].clone();
                    self.log.push(format!("call {name} {}", value(&Value::list(args))));
                }
                Event::Scroll { id, to, .. } => {
                    let drawing = self.view.drawing().unwrap();
                    let name = drawing.entries().iter().find(|e| e.id == id).map(|e| drawing.look(e).name.clone());
                    self.log.push(format!("scroll #{} {to}", name.unwrap()));
                    self.view.scrolled(id, to, to);
                }
                Event::Focus { id, args } => {
                    self.keyboard = self.takes_keyboard(id);
                    let name = self.view.drawing().unwrap().entries().iter().find(|e| e.id == id).map(|e| e.item);
                    let name = name.map(|i| self.view.drawing().unwrap().look_of(i).unwrap().name.to_string());
                    self.moved.push((name.unwrap_or_default(), args));
                }
                event => self.log.push(format!("{event:?}")),
            }
        }
    }

    pub fn press_with(&mut self, name: &str, field: u64, down: bool, repeats: bool) -> bool {
        self.send(name, field, down, repeats) == Taken::Used
    }

    pub fn send(&mut self, name: &str, field: u64, down: bool, repeats: bool) -> Taken {
        let (held, name) = match name.strip_suffix('+') {
            Some(held) => (held, "+"),
            None => name.rsplit_once('+').unwrap_or(("", name)),
        };
        let modifiers = held.split('+').filter(|p| !p.is_empty()).fold(0, |m, p| {
            m | match p {
                "shift" => SHIFT,
                "ctrl" => CONTROL,
                "cmd" => COMMAND,
                "option" => ALT,
                _ => panic!("no modifier {p}"),
            }
        });
        self.view.key(&Key { name, modifiers, field, down, repeats, sends: false }).unwrap()
    }

    pub fn press(&mut self, name: &str) -> bool {
        let used = self.press_with(name, 0, true, false);
        self.update();
        used
    }

    pub fn release(&mut self, name: &str) -> bool {
        let used = self.press_with(name, 0, false, false);
        self.update();
        used
    }

    pub fn id(&self, name: &str) -> u64 {
        let drawing = self.view.drawing().unwrap();
        drawing.entries().iter().find(|e| &*drawing.look(e).name == name).unwrap_or_else(|| panic!("no {name}")).id
    }

    pub fn get(&self, name: &str) -> String {
        value(&self.view.slots()[self.view.slot(name).unwrap()])
    }

    pub fn give_rows(&mut self, slot: &str, rows: Vec<i64>) {
        let len = rows.len() as u64;
        *self.given.given.borrow_mut() = Some(rows);
        let slot = self.view.slot(slot).unwrap();
        self.view.set(slot, Value::LongList(Rc::new(LongList { id: 1, len, version: 0 })));
        self.update();
    }

    pub fn edit_rows(&mut self, first: usize, removed: usize, added: &[i64]) {
        let mut given = self.given.given.borrow_mut();
        given.as_mut().unwrap().splice(first..first + removed, added.iter().copied());
        self.view.rows_changed(1, &[(first as u64, removed as u64, added.len() as u64)]).unwrap();
    }

    pub fn names(&mut self, before: &'static str) {
        *self.given.before_names.borrow_mut() = Some(before);
    }

    pub fn strings_asked(&self) -> u64 {
        self.given.asked.take()
    }

    pub fn rows(&self) -> Vec<i64> {
        self.given.given.borrow().clone().unwrap_or_default()
    }

    pub fn did(&self) -> bool {
        !self.log.is_empty()
    }

    pub fn took(&mut self) -> Vec<String> {
        mem::take(&mut self.log)
    }

    pub fn takes_keyboard(&self, id: u64) -> u64 {
        let drawing = self.view.drawing().unwrap();
        let app_s = drawing
            .entries()
            .iter()
            .find(|e| e.id == id)
            .is_some_and(|e| matches!(drawing.look(e).content, Content::Field(_) | Content::Content { .. }));
        if app_s { id } else { 0 }
    }

    pub fn work_control(&mut self, id: u64) -> bool {
        let drawing = self.view.drawing().unwrap();
        let Some(look) = drawing.entries().iter().find(|e| e.id == id).map(|e| drawing.look(e)) else { return false };
        let Content::Control(c) = &look.content else { return false };
        if look.flags & IS_DISABLED != 0 {
            return false;
        }
        if c.kind.flips() {
            let on = c.value == 0.0 || c.kind == ControlKind::RadioButton;
            self.view.changed(id, Value::Bool(on), false).unwrap();
        } else if c.kind == ControlKind::ComboBox {
            self.log.push(format!("{:?}", Event::Choose { id }));
        }
        true
    }

    pub fn find_links(self) -> Page {
        self.given.finds_links.set(true);
        self
    }

    pub fn give_keyboard(&mut self, flags: u32) -> u64 {
        if flags & FOCUSES == 0 {
            return 0;
        }
        self.keyboard = 0;
        self.view.focus(To::Pressed)
    }

    pub fn key(&mut self, name: &str) -> Taken {
        let taken = self.send(name, self.keyboard, true, false);
        self.update();
        taken
    }

    pub fn focus(&self) -> String {
        let Some(spot) = self.view.focused() else { return String::new() };
        let drawing = self.view.drawing().unwrap();
        let look = drawing.look_of(spot.item).unwrap();
        assert_ne!(look.flags & IS_FOCUSED, 0);
        let focused = drawing.entries().iter().filter(|e| drawing.look(e).flags & IS_FOCUSED != 0).count();
        assert_eq!(focused, 1);
        match spot.part {
            WHOLE => look.name.to_string(),
            part => format!("{}:{part}", look.name),
        }
    }
}
