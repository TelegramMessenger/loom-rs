use std::fmt;

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Place {
    pub file: u32,
    pub start: u32,
    pub end: u32,
}

impl Place {
    pub fn to(self, end: Place) -> Place {
        Place { file: self.file, start: self.start, end: end.end.max(self.start) }
    }

    pub fn is_nowhere(self) -> bool {
        self.end == 0
    }
}

impl fmt::Debug for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "@{}:{}..{}", self.file, self.start, self.end)
    }
}
