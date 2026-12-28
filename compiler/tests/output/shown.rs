use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt::Write;
use std::rc::Rc;
use std::sync::Arc;

use loom_page::drawing::{Content, Look, Text};
use loom_page::faults::{Fault, FaultKind};
use loom_page::host::{Format, Host};
use loom_page::keys::{Key, Taken};
use loom_page::layout::TextSize;
use loom_page::look::Theme;
use loom_page::pointer::{DOWN, LEFT, MOUSE, MOVE, Pointer, UP};
use loom_page::view::{Event, Logic, View};
use loom_page::{Document, Value};

use crate::cost::allocations;

pub fn function(name: &str) -> &str {
    let own = name.rsplit_once(".loom.").map(|(_, name)| name).or_else(|| name.strip_prefix('.'));
    own.or_else(|| name.strip_prefix("app.")).unwrap_or(name)
}

const COLORS: [&str; 10] =
    ["accent", "accentText", "text", "secondary", "warning", "outline", "card", "cardHover", "separator", "surface"];

#[derive(Default)]
struct App {
    calls: Rc<Cell<u32>>,
    faults: Rc<RefCell<Vec<String>>>,
}

impl Host for App {
    fn subscribe(&mut self, _: u64, _: u32, _: &[Value]) -> Option<Value> {
        None
    }

    fn unsubscribe(&mut self, _: u64) {}

    fn call(&mut self, _: u32, args: &[Value]) -> Value {
        self.calls.set(self.calls.get() + 1);
        args.first().cloned().unwrap_or(Value::Null)
    }

    fn string(&mut self, key: &str, args: &[Value]) -> Option<Rc<str>> {
        Some(format!("{key}{args:?}").into())
    }

    fn format(&mut self, format: Format, args: &[Value]) -> Option<Value> {
        Some(Value::string(&format!("{format:?}{args:?}")))
    }

    fn locale(&mut self) {}

    fn read_rows(&mut self, _: u64, _: u64, _: u64) -> Vec<Value> {
        Vec::new()
    }

    fn measure_text(&mut self, text: &Text, _: f64) -> TextSize {
        let length: usize = text.runs.iter().map(|r| r.text.chars().count()).sum();
        TextSize { width: length as f64 * 8.0, height: 19.2, baseline: 16.0, last_baseline: 16.0, lines: 1 }
    }

    fn measure(&mut self, look: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        matches!(look.content, Content::Field(_)).then_some((100.0, 22.0))
    }

    fn fault(&mut self, fault: &Fault) {
        let Fault { kind, component, file, line, details, .. } = fault;
        let kind = if *kind == FaultKind::Index { "index" } else { "steps" };
        self.faults.borrow_mut().push(format!("{kind} {component} {file}:{line} {details}"));
    }
}

pub struct Shown {
    pub view: View,
    pub now: f64,
    log: String,
    awaited: Vec<u64>,
    calls: Rc<Cell<u32>>,
    faults: Rc<RefCell<Vec<String>>>,
    pub allocations: usize,
}

impl Shown {
    pub fn open(document: Document, given: &[(&str, Value)]) -> Shown {
        Shown::laid_out(document, given, false)
    }

    pub fn laid_out(document: Document, given: &[(&str, Value)], right_to_left: bool) -> Shown {
        Shown::surrounded(document, given, Theme { right_to_left, ..Theme::default() })
    }

    pub fn surrounded(document: Document, given: &[(&str, Value)], mut theme: Theme) -> Shown {
        let app = App::default();
        let (calls, faults) = (app.calls.clone(), app.faults.clone());
        let empty: HashMap<_, _> =
            document.state.iter().map(|slot| (slot.name.clone(), slot.initial.clone())).collect();
        let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(app));
        for (name, value) in given {
            let slot = view.slot(name).unwrap_or_else(|| panic!("no state {name}"));
            view.give(slot, value.clone());
        }
        let missing: Vec<_> =
            view.missing().into_iter().map(|name| (view.slot(name).unwrap(), empty[name].clone())).collect();
        for (slot, value) in missing {
            view.give(slot, value);
        }
        theme.screen_reader = true;
        for (n, name) in COLORS.into_iter().enumerate() {
            theme.colors.insert(name.into(), 0xff00_0000 + 0x10101 * (n as u32 + 1));
        }
        view.set_theme(theme);
        Shown::over(view, calls, faults)
    }

    pub fn over(mut view: View, calls: Rc<Cell<u32>>, faults: Rc<RefCell<Vec<String>>>) -> Shown {
        view.resize(400.0, 600.0, 1.0);
        Shown::sized(view, calls, faults)
    }

    pub fn sized(view: View, calls: Rc<Cell<u32>>, faults: Rc<RefCell<Vec<String>>>) -> Shown {
        let mut page =
            Shown { view, now: 10.0, log: String::new(), awaited: Vec::new(), calls, faults, allocations: 0 };
        page.update();
        page
    }

    pub fn update(&mut self) {
        for _ in 0..16 {
            let before = allocations();
            self.view.update(self.now);
            self.allocations += allocations() - before;
            self.events();
            if !self.view.needs_update() {
                return;
            }
        }
        panic!("the page never rests");
    }

    pub fn wait(&mut self, seconds: f64) {
        self.now += seconds;
        self.update();
    }

    fn function(&self, index: u32) -> String {
        let name = &self.view.document().functions[index as usize];
        function(name).to_owned()
    }

    fn events(&mut self) {
        while let Some(event) = self.view.next_event() {
            let line = match event {
                Event::Call { function, args } => format!("{}{args:?}", self.function(function)),
                Event::Await { call, function, args } => {
                    self.awaited.push(call);
                    format!("await {}{args:?}", self.function(function))
                }
                Event::Cancel { call, function } => {
                    self.awaited.retain(|awaited| *awaited != call);
                    format!("cancel {}", self.function(function))
                }
                Event::Failed { function, error } => format!("failed {} {error:?}", self.function(function)),
                Event::Named { name, args } => format!("emit {name}{args:?}"),
                Event::State { name, value } => format!("{name} = {value:?}"),
                Event::Scroll { to, .. } => format!("scroll {to}"),
                Event::Focus { args, .. } => format!("focus {args:?}"),
                other => format!("{other:?}"),
            };
            self.log.push_str(&line);
            self.log.push('\n');
        }
    }

    pub fn awaits(&self) -> bool {
        !self.awaited.is_empty()
    }

    pub fn answer(&mut self, answer: Result<Value, Value>) {
        let call = self.awaited.remove(0);
        assert!(self.view.answer(call, answer));
        self.update();
    }

    pub fn deliver(&mut self, value: Value) {
        assert!(self.view.deliver(1, value));
        self.update();
    }

    fn point(&mut self, pointer: Pointer) {
        self.now += 0.01;
        let before = allocations();
        self.view.advance(self.now);
        self.view.pointer(&pointer);
        self.allocations += allocations() - before;
        self.update();
    }

    pub fn at(&mut self, action: u32, button: u32, x: f64, y: f64) {
        self.point(Pointer { action, kind: MOUSE, button, clicks: 1, x, y, ..Pointer::default() });
    }

    pub fn click_holding(&mut self, x: f64, y: f64, modifiers: u32) {
        for action in [MOVE, DOWN, UP] {
            self.point(Pointer { action, kind: MOUSE, button: LEFT, clicks: 1, x, y, modifiers, ..Pointer::default() });
        }
    }

    pub fn gesture(&mut self, action: u32, phase: u32, amount: f64) {
        self.point(Pointer { action, kind: MOUSE, x: 20.0, y: 20.0, phase, amount, ..Pointer::default() });
    }

    fn press(&mut self, name: &str, modifiers: u32, field: u64) -> bool {
        let taken = self.view.key(&Key { name, modifiers, down: true, repeats: false, field, sends: true }).unwrap();
        self.view.key(&Key { name, modifiers, down: false, repeats: false, field, sends: true }).unwrap();
        self.update();
        taken == Taken::Used
    }

    pub fn key(&mut self, name: &str, modifiers: u32) -> bool {
        self.press(name, modifiers, 0)
    }

    pub fn key_in_field(&mut self, control: usize, name: &str) -> bool {
        let field = self.control(control);
        self.press(name, 0, field)
    }

    pub fn scroll(&mut self, to: f64) {
        let drawing = self.view.drawing().unwrap();
        let is_scroll = |look: &Look| matches!(look.content, Content::Scroll(_));
        let id = drawing.entries().iter().find(|entry| is_scroll(drawing.look(entry))).unwrap().id;
        self.view.scrolled(id, to, to);
        self.update();
    }

    pub fn set(&mut self, name: &str, value: Value) {
        let slot = self.view.slot(name).unwrap();
        self.view.give(slot, value);
        self.update();
    }

    pub fn texts(&self) -> Vec<String> {
        let drawing = self.view.drawing().unwrap();
        let text = |look: &Look| match &look.content {
            Content::Text(t) => Some(t.runs.iter().map(|run| &*run.text).collect()),
            _ => None,
        };
        drawing.entries().iter().filter_map(|entry| text(drawing.look(entry))).collect()
    }

    pub fn ids_of(&self, text: &str) -> Vec<u64> {
        let drawing = self.view.drawing().unwrap();
        let is_it = |look: &Look| match &look.content {
            Content::Text(t) => t.runs.iter().map(|run| &*run.text).collect::<String>() == text,
            _ => false,
        };
        drawing.entries().iter().filter(|entry| is_it(drawing.look(entry))).map(|entry| entry.id).collect()
    }

    pub fn place_of(&self, text: &str) -> (f64, f64) {
        self.places_of(text).next().unwrap_or_else(|| panic!("no {text}\n{}", self.told()))
    }

    pub fn places_of(&self, text: &str) -> impl Iterator<Item = (f64, f64)> {
        self.frames_of(text).map(|[x, y, width, height]| (x + width / 2.0, y + height / 2.0))
    }

    pub fn frames_of(&self, text: &str) -> impl Iterator<Item = [f64; 4]> {
        self.frames_where(move |look| match &look.content {
            Content::Text(t) => t.runs.iter().map(|run| &*run.text).collect::<String>() == text,
            _ => &*look.name == text,
        })
    }

    pub fn frames_where(&self, is_it: impl Fn(&Look) -> bool) -> impl Iterator<Item = [f64; 4]> {
        let drawing = self.view.drawing().unwrap();
        let layout = self.view.layout().unwrap();
        drawing.entries().iter().filter(move |entry| is_it(drawing.look(entry))).map(|entry| {
            let (mut x, mut y) = (0.0, 0.0);
            let mut up = Some(entry.parent);
            while let Some(parent) = up.and_then(|up| drawing.entries().get(up as usize)) {
                let frame = layout.frame(parent.item);
                (x, y) = (x + frame.x, y + frame.y);
                up = Some(parent.parent);
            }
            let frame = layout.frame(entry.item);
            [x + frame.x, y + frame.y, frame.width, frame.height]
        })
    }

    pub fn click(&mut self, text: &str) {
        let (x, y) = self.place_of(text);
        self.click_at(x, y);
    }

    fn control(&self, control: usize) -> u64 {
        let drawing = self.view.drawing().unwrap();
        let is_control = |look: &Look| matches!(look.content, Content::Control(_) | Content::Field(_));
        drawing.entries().iter().filter(|entry| is_control(drawing.look(entry))).nth(control).unwrap().id
    }

    pub fn change(&mut self, control: usize, value: Value) {
        let id = self.control(control);
        self.view.changed(id, value, true).unwrap();
        self.update();
    }

    pub fn faults(&mut self) -> Vec<String> {
        self.faults.take()
    }

    pub fn calls(&self) -> u32 {
        self.calls.get()
    }

    pub fn click_at(&mut self, x: f64, y: f64) {
        self.click_with(LEFT, x, y);
    }

    pub fn click_with(&mut self, button: u32, x: f64, y: f64) {
        self.at(MOVE, 0, x, y);
        self.at(DOWN, button, x, y);
        self.at(UP, button, x, y);
    }

    pub fn drag_down(&mut self, text: &str, by: f64) {
        let (x, y) = self.place_of(text);
        self.at(MOVE, 0, x, y);
        self.at(DOWN, LEFT, x, y);
        self.at(MOVE, LEFT, x, y + by / 2.0);
        self.at(MOVE, LEFT, x, y + by);
        self.at(UP, LEFT, x, y + by);
        self.wait(1.0);
    }

    pub fn did(&mut self) -> String {
        std::mem::take(&mut self.log)
    }

    pub fn told(&self) -> String {
        let drawing = self.view.drawing().unwrap();
        let layout = self.view.layout().unwrap();
        let mut out = String::new();
        for entry in drawing.entries() {
            let mut look = drawing.look(entry).clone();
            if let Content::Text(text) = &mut look.content {
                text.layout = 0;
            }
            let _ = writeln!(out, "{} {:?} {look:?}", entry.parent as i32, layout.frame(entry.item));
        }
        out
    }
}
