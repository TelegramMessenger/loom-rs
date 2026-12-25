use std::collections::HashMap;
use std::mem;
use std::rc::Rc;

use crate::host::Host;
use crate::{FaultCode, FaultPlace, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FaultKind {
    Index,
    Steps,
}

impl FaultKind {
    pub fn message(self) -> &'static str {
        match self {
            FaultKind::Index => "an index is outside its list",
            FaultKind::Steps => "a loop ran for too many steps, and its action was stopped",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fault<'a> {
    pub kind: FaultKind,
    pub component: &'a str,
    pub file: &'a str,
    pub line: u32,
    pub details: &'a str,
}

#[derive(Clone, Copy, Debug)]
pub enum Failure<'a> {
    Outside { index: &'a Value, items: usize },
    OutOfSteps { limit: i64 },
}

impl Failure<'_> {
    fn kind(self) -> FaultKind {
        match self {
            Failure::Outside { .. } => FaultKind::Index,
            Failure::OutOfSteps { .. } => FaultKind::Steps,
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
            Failure::OutOfSteps { limit } => format!("{limit} steps"),
        }
    }
}

impl FaultCode {
    fn kind(self) -> FaultKind {
        match self {
            FaultCode::Index { .. } | FaultCode::Write { .. } => FaultKind::Index,
            FaultCode::Loop { .. } => FaultKind::Steps,
        }
    }
}

pub(crate) struct Faults {
    places: Rc<[FaultPlace]>,
    found: Option<Box<Found>>,
}

struct Found {
    by_code: Box<[u32]>,
    first_of_line: Box<[u32]>,
    told: Box<[bool]>,
}

impl Found {
    fn of(places: &[FaultPlace]) -> Box<Found> {
        let mut by_code: Box<[u32]> = (0..places.len() as u32).collect();
        by_code.sort_by_key(|&i| places[i as usize].code);
        let mut lines = HashMap::with_capacity(places.len());
        let first =
            |(i, p): (usize, &FaultPlace)| *lines.entry((p.code.kind(), p.file.clone(), p.line)).or_insert(i as u32);
        let first_of_line = places.iter().enumerate().map(first).collect();
        Box::new(Found { by_code, first_of_line, told: vec![false; places.len()].into() })
    }
}

impl Faults {
    pub(crate) fn of(places: &Rc<[FaultPlace]>) -> Option<Box<Faults>> {
        (!places.is_empty()).then(|| Box::new(Faults { places: places.clone(), found: None }))
    }

    pub(crate) fn place(&mut self, expr: usize, at: usize) -> Option<u32> {
        let Faults { places, found } = self;
        let by_code = &found.get_or_insert_with(|| Found::of(places)).by_code;
        let code = FaultCode::Index { expr: expr as i32, at: at as u32 };
        by_code.binary_search_by_key(&code, |&i| places[i as usize].code).ok().map(|at| by_code[at])
    }

    pub(crate) fn tell(&mut self, place: u32, failure: Failure, app: &mut dyn Host) {
        let Faults { places, found } = self;
        let kind = failure.kind();
        let Some(at) = places.get(place as usize).filter(|p| p.code.kind() == kind) else { return };
        let found = found.get_or_insert_with(|| Found::of(places));
        let line = found.first_of_line[place as usize] as usize;
        if !mem::replace(&mut found.told[line], true) {
            let details = failure.details();
            let FaultPlace { component, file, line, .. } = at;
            app.fault(&Fault { kind, component, file, line: *line, details: &details });
        }
    }
}
