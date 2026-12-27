use std::collections::HashMap;
use std::rc::Rc;

use crate::host::Host;
use crate::{FaultCode, FaultPlace, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FaultKind {
    Index,
    Steps,
    Recursion,
    App,
    Number,
    Expression,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stops {
    Action,
    Boundary,
}

impl FaultKind {
    pub fn message(self) -> &'static str {
        match self {
            FaultKind::Index => "an index is outside its list",
            FaultKind::Steps => "a loop ran for too many steps, and its action was stopped",
            FaultKind::Recursion => "functions call each other too deep",
            FaultKind::App => "the app's own code failed",
            FaultKind::Number => "a size isn't a number",
            FaultKind::Expression => "an expression ran for too many steps",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fault<'a> {
    pub kind: FaultKind,
    pub stops: Stops,
    pub component: &'a str,
    pub file: &'a str,
    pub line: u32,
    pub details: &'a str,
}

#[derive(Clone, Copy, Debug)]
pub enum Failure<'a> {
    Outside { index: &'a Value, items: usize },
    OutOfSteps { limit: i64 },
    TooDeep { limit: usize },
    TooLong { limit: i64 },
    NotANumber { size: &'static str },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mistake {
    kind: FaultKind,
    code: Option<(u32, u32)>,
    place: Option<u32>,
    details: Box<str>,
}

impl Mistake {
    pub(crate) fn of(place: u32, failure: Failure) -> Mistake {
        Mistake { kind: failure.kind(), code: None, place: Some(place), details: failure.details().into() }
    }

    pub(crate) fn of_the_app(words: &str) -> Mistake {
        Mistake { kind: FaultKind::App, code: None, place: None, details: words.into() }
    }

    pub(crate) fn has_place(&self) -> bool {
        self.code.is_some() || self.place.is_some()
    }

    pub(crate) fn is_repeat_of(&self, other: &Mistake) -> bool {
        (self.kind, self.code, self.place) == (other.kind, other.code, other.place)
    }
}

impl Failure<'_> {
    fn kind(self) -> FaultKind {
        match self {
            Failure::Outside { .. } => FaultKind::Index,
            Failure::OutOfSteps { .. } => FaultKind::Steps,
            Failure::TooDeep { .. } => FaultKind::Recursion,
            Failure::TooLong { .. } => FaultKind::Expression,
            Failure::NotANumber { .. } => FaultKind::Number,
        }
    }

    fn details(self) -> String {
        match self {
            Failure::Outside { index, items } => {
                let index = match index {
                    Value::Null => "nil".into(),
                    Value::Int(_) | Value::Double(_) => index.text(),
                    Value::Bool(_) => "a bool".into(),
                    Value::String(_) => "a text".into(),
                    Value::List(_) | Value::LongList(_) => "a list".into(),
                    Value::Record(_) => "a record".into(),
                };
                format!("index {index}, {items} item{}", if items == 1 { "" } else { "s" })
            }
            Failure::OutOfSteps { limit } | Failure::TooLong { limit } => format!("{limit} steps"),
            Failure::TooDeep { limit } => format!("{limit} calls"),
            Failure::NotANumber { size } => size.into(),
        }
    }
}

impl FaultCode {
    fn told_in_views(self) -> Option<FaultKind> {
        match self {
            FaultCode::Index { .. } | FaultCode::Write { .. } => Some(FaultKind::Index),
            FaultCode::Loop { .. } => Some(FaultKind::Steps),
            FaultCode::Expression { .. } => None,
        }
    }
}

pub(crate) struct Faults {
    places: Rc<[FaultPlace]>,
    found: Option<Box<Found>>,
    stopping: Option<Box<Stopping>>,
}

#[derive(Default)]
struct Stopping {
    mistake: Option<Box<Mistake>>,
    told_elsewhere: Vec<(FaultKind, Option<(u32, u32)>)>,
}

struct Found {
    by_code: Box<[u32]>,
    first_of_line: Box<[u32]>,
    told: Box<[u8]>,
}

impl Found {
    fn of(places: &[FaultPlace]) -> Box<Found> {
        let mut by_code: Box<[u32]> = (0..places.len() as u32).collect();
        by_code.sort_by_key(|&i| places[i as usize].code);
        let mut lines = HashMap::with_capacity(places.len());
        let first = |(i, p): (usize, &FaultPlace)| {
            *lines.entry((p.code.told_in_views(), p.file.clone(), p.line)).or_insert(i as u32)
        };
        let first_of_line = places.iter().enumerate().map(first).collect();
        Box::new(Found { by_code, first_of_line, told: vec![0; places.len()].into() })
    }

    fn is_first(&mut self, place: u32, kind: FaultKind) -> bool {
        let line = self.first_of_line[place as usize] as usize;
        let bit = 1 << kind as u8;
        let is_first = self.told[line] & bit == 0;
        self.told[line] |= bit;
        is_first
    }
}

impl Faults {
    pub(crate) fn of(places: &Rc<[FaultPlace]>) -> Option<Box<Faults>> {
        (!places.is_empty()).then(|| Box::new(Faults { places: places.clone(), found: None, stopping: None }))
    }

    pub(crate) fn stopping(places: Rc<[FaultPlace]>) -> Box<Faults> {
        Box::new(Faults { places, found: None, stopping: Some(Box::default()) })
    }

    pub(crate) fn stop(&mut self, mistake: impl FnOnce() -> Mistake) -> bool {
        let Some(stopping) = &mut self.stopping else { return false };
        stopping.mistake.get_or_insert_with(|| Box::new(mistake()));
        true
    }

    pub(crate) fn stops(&self) -> bool {
        self.stopping.is_some()
    }

    pub(crate) fn blame(&mut self, expr: usize, at: usize) {
        let place = self.place(FaultCode::Index { expr: expr as i32, at: at as u32 });
        if let Some(mistake) = self.stopping.as_mut().and_then(|s| s.mistake.as_mut()) {
            mistake.code = Some((expr as u32, at as u32));
            mistake.place = place;
        }
    }

    pub(crate) fn take(&mut self) -> Option<Box<Mistake>> {
        self.stopping.as_mut()?.mistake.take()
    }

    pub(crate) fn tell_stopped(&mut self, mistake: &Mistake, stops: Stops, app: &mut dyn Host) {
        if stops == Stops::Action && !self.is_first(mistake) {
            return;
        }
        let place = mistake.place.and_then(|place| self.places.get(place as usize));
        let (component, file, line) = place.map_or(("", "", 0), |p| (&*p.component, &*p.file, p.line));
        app.fault(&Fault { kind: mistake.kind, stops, component, file, line, details: &mistake.details });
    }

    fn is_first(&mut self, mistake: &Mistake) -> bool {
        let Faults { places, found, stopping } = self;
        if let Some(place) = mistake.place {
            return found.get_or_insert_with(|| Found::of(places)).is_first(place, mistake.kind);
        }
        let Some(stopping) = stopping else { return false };
        let one = (mistake.kind, mistake.code);
        let is_first = !stopping.told_elsewhere.contains(&one);
        if is_first {
            stopping.told_elsewhere.push(one);
        }
        is_first
    }

    pub(crate) fn place(&mut self, code: FaultCode) -> Option<u32> {
        let Faults { places, found, .. } = self;
        if places.is_empty() {
            return None;
        }
        let by_code = &found.get_or_insert_with(|| Found::of(places)).by_code;
        by_code.binary_search_by_key(&code, |&i| places[i as usize].code).ok().map(|at| by_code[at])
    }

    pub(crate) fn tell(&mut self, place: u32, failure: Failure, app: &mut dyn Host) {
        let Faults { places, found, .. } = self;
        let kind = failure.kind();
        let Some(at) = places.get(place as usize).filter(|p| p.code.told_in_views() == Some(kind)) else { return };
        let found = found.get_or_insert_with(|| Found::of(places));
        if found.is_first(place, kind) {
            let details = failure.details();
            let FaultPlace { component, file, line, .. } = at;
            app.fault(&Fault { kind, stops: Stops::Action, component, file, line: *line, details: &details });
        }
    }
}
