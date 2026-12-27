use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write;
use std::rc::Rc;
use std::sync::Arc;

use loom_page::drawing::{Content, ControlKind, Kind, Look, Shadow, Style, Text};
use loom_page::host::{Format, Host};
use loom_page::layout::TextSize;
use loom_page::look::Theme;
use loom_page::pointer::{DOWN, LEFT, MOUSE, MOVE, Pointer, RIGHT, UP};
use loom_page::view::{Event, Logic, View};
use loom_page::{Document, LongList, Record, Value};

const START: f64 = 1_750_000_000.0;
const COLORS: [&str; 10] =
    ["accent", "accentText", "text", "secondary", "warning", "outline", "card", "cardHover", "separator", "surface"];

pub fn plain(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

fn without_its_kind(value: Value) -> Value {
    match value {
        Value::Double(n) if n.fract() == 0.0 => Value::Int(n as i64),
        _ => value,
    }
}

#[derive(Default)]
struct Calls {
    log: String,
    subscriptions: Vec<(String, u64)>,
}

struct App {
    calls: Rc<RefCell<Calls>>,
    names: Vec<String>,
    returns: HashMap<String, Value>,
}

impl App {
    fn answer(&self, function: u32) -> Option<Value> {
        self.returns.get(&self.names[function as usize]).cloned()
    }
}

impl Host for App {
    fn subscribe(&mut self, id: u64, function: u32, args: &[Value]) -> Option<Value> {
        let name = self.names[function as usize].clone();
        let mut calls = self.calls.borrow_mut();
        let _ = writeln!(calls.log, "subscribe {name} {args:?}");
        calls.subscriptions.push((name, id));
        self.answer(function)
    }

    fn unsubscribe(&mut self, id: u64) {
        let mut calls = self.calls.borrow_mut();
        if let Some(at) = calls.subscriptions.iter().position(|known| known.1 == id) {
            let (name, _) = calls.subscriptions.remove(at);
            let _ = writeln!(calls.log, "unsubscribe {name}");
        }
    }

    fn call(&mut self, function: u32, _: &[Value]) -> Value {
        self.answer(function).unwrap_or_default()
    }

    fn string(&mut self, key: &str, args: &[Value]) -> Option<Rc<str>> {
        Some(format!("{key}{args:?}").into())
    }

    fn format(&mut self, format: Format, args: &[Value]) -> Option<Value> {
        Some(Value::string(&format!("{format:?}{args:?}")))
    }

    fn locale(&mut self) {}

    fn read_rows(&mut self, list: u64, first: u64, count: u64) -> Vec<Value> {
        (first..first + count).map(|n| row(list, n as i64)).collect()
    }

    fn measure_text(&mut self, text: &Text, width: f64) -> TextSize {
        let size = text.runs.first().map_or(16.0, |run| run.font.size);
        let length: usize = text.runs.iter().map(|run| run.text.chars().count()).sum();
        let full = length as f64 * size / 2.0;
        let lines = if width > size && full > width { (full / width).ceil() } else { 1.0 };
        let height = lines * size * 1.2;
        let last_baseline = height - size * 0.2;
        TextSize { width: full.min(width.max(size)), height, baseline: size, last_baseline, lines: lines as u32 }
    }

    fn measure(&mut self, look: &Look, _: f64, _: f64) -> Option<(f64, f64)> {
        match look.content {
            Content::Field(_) => Some((100.0, 22.0)),
            Content::Image { .. } => Some((20.0, 20.0)),
            _ => None,
        }
    }
}

fn row(list: u64, n: i64) -> Value {
    let pairs = [("id", Value::Int(list as i64 * 1_000_000 + n)), ("n", Value::Int(n))];
    Value::Record(Record::from_pairs(pairs.into_iter().map(|(name, value)| (name.into(), value))))
}

fn as_drawn(shadow: &mut Shadow) {
    let alpha = f64::from(shadow.color >> 24) * shadow.opacity;
    shadow.color = shadow.color & 0xff_ffff | (alpha.round() as u32) << 24;
    shadow.opacity = 1.0;
    (shadow.x, shadow.y) = ((shadow.x * 100.0).round() / 100.0, (shadow.y * 100.0).round() / 100.0);
}

fn without_scrolling(look: &mut Look) {
    if look.kind == Kind::Scroll {
        look.kind = Kind::Group;
        look.content = Content::None;
        look.style.take_if(|style| **style == Style { clips: style.clips, ..Style::default() });
    }
}

fn is_plain(look: &Look) -> bool {
    let is_bare = look.style.is_none() && look.swipe.is_none() && look.app.is_none() && look.name.is_empty();
    look.kind == Kind::Group && look.flags == 0 && look.content == Content::None && is_bare
}

pub struct Shown {
    pub view: View,
    now: f64,
    names: Vec<String>,
    calls: Rc<RefCell<Calls>>,
    waiting: Vec<(String, u64)>,
}

impl Shown {
    pub fn open(
        document: Document,
        first: &[(String, Value)],
        returns: &HashMap<String, Value>,
        size: (f64, f64),
    ) -> Shown {
        let names: Vec<String> = document.functions.iter().map(|name| plain(name)).collect();
        let calls = Rc::<RefCell<Calls>>::default();
        let app = App { calls: calls.clone(), names: names.clone(), returns: returns.clone() };
        let mut view = View::with_host(Arc::new(Logic::prepare(&document)), document, Box::new(app));
        let mut theme = Theme { screen_reader: true, ..Theme::default() };
        for (n, name) in COLORS.into_iter().enumerate() {
            theme.colors.insert(name.into(), 0xff00_0000 + 0x10101 * (n as u32 + 1));
        }
        for (name, color) in [("white", 0xffff_ffff), ("black", 0xff00_0000), ("clear", 0)] {
            theme.colors.insert(name.into(), color);
        }
        view.set_theme(theme);
        view.resize(size.0, size.1, 1.0);
        for (name, value) in first {
            if let Some(slot) = view.slot(name) {
                view.give(slot, value.clone());
            }
        }
        let mut page = Shown { view, now: START, names, calls, waiting: Vec::new() };
        page.update();
        page
    }

    pub fn update(&mut self) {
        for _ in 0..16 {
            self.view.update(self.now);
            self.events();
            if !self.view.needs_update() {
                return;
            }
        }
    }

    pub fn wait(&mut self, seconds: f64) {
        let target = self.now + seconds;
        for _ in 0..2000 {
            let next = self.view.next();
            if next > target {
                break;
            }
            self.now = next.max(self.now);
            self.update();
        }
        self.now = target;
        self.update();
    }

    fn events(&mut self) {
        while let Some(event) = self.view.next_event() {
            let name = |function: u32| self.names[function as usize].clone();
            let line = match event {
                Event::Call { function, args } => format!("call {} {args:?}", name(function)),
                Event::Await { call, function, args } => {
                    self.waiting.push((name(function), call));
                    format!("await {} {args:?}", name(function))
                }
                Event::Cancel { call, function } => {
                    self.waiting.retain(|known| known.1 != call);
                    format!("cancel {}", name(function))
                }
                Event::Failed { function, error } => format!("failed {} {error:?}", name(function)),
                Event::Named { name, args } => {
                    let args: Vec<Value> = args.into_iter().map(without_its_kind).collect();
                    format!("emit {} {args:?}", plain(&name))
                }
                Event::State { .. } => continue,
                Event::Scroll { to, .. } => format!("scroll {to}"),
                Event::Focus { id, args } => {
                    let entries = self.view.drawing().map_or(&[][..], |drawing| drawing.entries());
                    format!("focus {:?} {args:?}", entries.iter().position(|entry| entry.id == id))
                }
                other => format!("{other:?}"),
            };
            self.calls.borrow_mut().log += &(line + "\n");
        }
    }

    pub fn did(&mut self) -> String {
        std::mem::take(&mut self.calls.borrow_mut().log)
    }

    pub fn answer(&mut self, name: &str, answer: Result<Value, Value>) -> Result<(), String> {
        let at = self.waiting.iter().position(|known| known.0 == plain(name)).ok_or(format!("no call of {name}"))?;
        let (_, call) = self.waiting.remove(at);
        self.view.answer(call, answer);
        self.update();
        Ok(())
    }

    pub fn deliver(&mut self, name: &str, value: Value) -> Result<(), String> {
        let found = self.calls.borrow().subscriptions.iter().rev().find(|known| known.0 == plain(name)).map(|s| s.1);
        self.view.deliver(found.ok_or(format!("no source {name}"))?, value);
        self.update();
        Ok(())
    }

    pub fn set(&mut self, name: &str, value: Value) -> Result<(), String> {
        let slot = self.view.slot(name).ok_or(format!("no state {name}"))?;
        self.view.give(slot, value);
        self.update();
        Ok(())
    }

    pub fn has(&self, name: &str) -> bool {
        self.view.slot(name).is_some()
    }

    pub fn long(&mut self, name: &str, len: u64) -> Result<(), String> {
        self.set(name, Value::LongList(Rc::new(LongList { id: 1, len, version: 0 })))
    }

    pub fn rows(&mut self, name: &str, len: i64) -> Result<(), String> {
        self.set(name, Value::list((0..len).map(|n| row(1, n)).collect()))
    }

    pub fn send(&mut self, name: &str, args: &[Value]) -> Result<(), String> {
        let names = [name.to_owned(), format!("on{name}")];
        let _ = names.iter().any(|name| self.view.send(name, args));
        self.update();
        Ok(())
    }

    pub fn tap(&mut self, id: &str) -> Result<(), String> {
        let is_there = self.view.tap(id);
        self.update();
        if is_there { Ok(()) } else { Err(format!("nothing with the id {id}")) }
    }

    pub fn move_row(&mut self, id: &str, to: u64) -> Result<(), String> {
        let moved = self.view.move_row(id, to).map_err(str::to_owned);
        self.update();
        moved
    }

    pub fn resize(&mut self, width: f64, height: f64) {
        self.view.resize(width, height, 1.0);
        self.update();
    }

    pub fn scroll(&mut self, to: f64) -> Result<(), String> {
        let drawing = self.view.drawing().ok_or("nothing drawn")?;
        let found = drawing.entries().iter().find(|entry| drawing.look(entry).kind == Kind::Scroll);
        let id = found.ok_or("nothing to scroll")?.id;
        self.view.scrolled(id, to, to);
        self.update();
        Ok(())
    }

    pub fn places(&self) -> Vec<(f64, f64)> {
        let (Some(drawing), Some(layout)) = (self.view.drawing(), self.view.layout()) else { return Vec::new() };
        let mut places: Vec<(f64, f64)> = Vec::new();
        for entry in drawing.entries() {
            let frame = layout.frame(entry.item);
            let (mut x, mut y) = (frame.x + frame.width / 2.0, frame.y + frame.height / 2.0);
            let mut up = entry.parent;
            while let Some(parent) = drawing.entries().get(up as usize) {
                let frame = layout.frame(parent.item);
                (x, y) = (x + frame.x, y + frame.y);
                up = parent.parent;
            }
            if !places.contains(&(x, y)) {
                places.push((x, y));
            }
        }
        places
    }

    pub fn spoken(&self) -> Vec<String> {
        let entries = self.view.spoken().map_or(&[][..], |speech| speech.entries());
        let said = entries.iter().map(|it| {
            let words = (&it.label, &it.value_text, &it.help, &it.actions);
            let numbers = (it.value, it.min, it.max, it.step, it.place, it.places);
            format!("{} {:?} {} {words:?} {numbers:?}", it.parent as i32, it.role, it.flags)
        });
        said.collect()
    }

    pub fn stops(&self) -> Vec<String> {
        let Some(layout) = self.view.layout() else { return Vec::new() };
        let stops = self.view.stops();
        stops.iter().map(|spot| format!("{:?}", layout.frame(spot.item))).collect()
    }

    fn at(&mut self, action: u32, button: u32, (x, y): (f64, f64)) {
        self.now += 0.01;
        self.view.advance(self.now);
        self.view.pointer(&Pointer { action, kind: MOUSE, button, clicks: 1, x, y, ..Pointer::default() });
        self.update();
    }

    pub fn click(&mut self, at: (f64, f64)) {
        self.at(MOVE, 0, at);
        self.at(DOWN, LEFT, at);
        self.at(UP, LEFT, at);
    }

    pub fn ask_for_menu(&mut self, at: (f64, f64)) {
        self.at(DOWN, RIGHT, at);
        self.at(UP, RIGHT, at);
    }

    pub fn told(&self, with_scrolling: bool) -> Vec<String> {
        let (Some(drawing), Some(layout)) = (self.view.drawing(), self.view.layout()) else { return Vec::new() };
        let mut told = Vec::new();
        let mut kept: Vec<(i32, f64, f64)> = Vec::new();
        for entry in drawing.entries() {
            let mut frame = layout.frame(entry.item);
            let (parent, x, y) = kept.get(entry.parent as usize).copied().unwrap_or((-1, 0.0, 0.0));
            let mut look = drawing.look(entry).clone();
            if !with_scrolling {
                without_scrolling(&mut look);
            }
            if let Some(style) = look.style.as_mut()
                && (style.scale, style.grow, style.tilt, style.rotation) == ((1.0, 1.0), (1.0, 1.0), (0.0, 0.0), 0.0)
                && style.matrix.is_none()
            {
                style.anchor = (0.5, 0.5);
                if **style == Style::default() {
                    look.style = None;
                }
            }
            if let Some(style) = look.style.as_mut()
                && style.gradient.as_ref().is_some_and(|over| over.stops.iter().all(|(_, color)| color >> 24 == 0xff))
            {
                style.background = 0;
            }
            if let Some(shadow) = look.style.as_mut().and_then(|style| style.shadow.as_mut()) {
                as_drawn(shadow);
            }
            if is_plain(&look) && entry.parent as i32 >= 0 {
                kept.push((parent, x + frame.x, y + frame.y));
                continue;
            }
            kept.push((told.len() as i32, 0.0, 0.0));
            (frame.x, frame.y) = (frame.x + x, frame.y + y);
            if let Content::Text(text) = &mut look.content {
                text.layout = 0;
            }
            if let Content::Control(control) = &mut look.content
                && control.kind == ControlKind::ComboBox
                && control.titles.is_empty()
            {
                control.value = 0.0;
            }
            told.push(format!("{parent} {frame:?} {look:?}"));
        }
        told
    }
}
