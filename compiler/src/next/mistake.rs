use super::place::Place;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mistake {
    pub severity: Severity,
    pub place: Place,
    pub message: String,
    pub help: Option<String>,
    pub notes: Vec<Note>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub place: Place,
    pub message: String,
}

impl Mistake {
    pub fn error(place: Place, message: impl Into<String>) -> Mistake {
        Mistake { severity: Severity::Error, place, message: message.into(), help: None, notes: Vec::new() }
    }

    pub fn warning(place: Place, message: impl Into<String>) -> Mistake {
        Mistake { severity: Severity::Warning, ..Mistake::error(place, message) }
    }

    pub fn help(mut self, help: impl Into<String>) -> Mistake {
        self.help = Some(help.into());
        self
    }

    pub fn note(mut self, place: Place, message: impl Into<String>) -> Mistake {
        self.notes.push(Note { place, message: message.into() });
        self
    }

    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }
}
