use std::rc::Rc;

use crate::layout::Aim;
use crate::pointer::{ALT, COMMAND, CONTROL, SHIFT};
use crate::value::Value;

const NAMES: [&str; 28] = [
    "return",
    "space",
    "tab",
    "escape",
    "left",
    "right",
    "up",
    "down",
    "pageUp",
    "pageDown",
    "home",
    "end",
    "delete",
    "forwardDelete",
    "menu",
    "insert",
    "f1",
    "f2",
    "f3",
    "f4",
    "f5",
    "f6",
    "f7",
    "f8",
    "f9",
    "f10",
    "f11",
    "f12",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    Unused,
    Used,
    LeavesForward,
    LeavesBack,
}

impl Taken {
    pub(crate) fn by(used: bool) -> Taken {
        if used { Taken::Used } else { Taken::Unused }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key<'a> {
    pub name: &'a str,
    pub modifiers: u32,
    pub field: u64,
    pub down: bool,
    pub repeats: bool,
    pub sends: bool,
}

pub(crate) fn code(name: &str) -> Option<u32> {
    if let Some(at) = NAMES.iter().position(|n| *n == name) {
        return Some(u32::from(char::MAX) + 1 + at as u32);
    }
    let mut chars = name.chars();
    let c = chars.next().filter(|_| chars.next().is_none())?;
    let is_key = !c.is_control() && !c.is_whitespace() && !c.is_uppercase();
    is_key.then_some(u32::from(c))
}

impl Key<'_> {
    fn is_character(&self) -> bool {
        self.name.chars().nth(1).is_none()
    }

    fn types(&self) -> bool {
        self.is_character() && self.modifiers & (CONTROL | COMMAND) == 0
    }

    pub(crate) fn is_for_page(&self, takes_tab: bool) -> bool {
        !self.types() && self.name != "menu" && (takes_tab || self.name != "tab")
    }

    pub(crate) fn is_for_field(&self) -> bool {
        if self.is_character() {
            return !self.types();
        }
        matches!(self.name, "return" | "up" | "down" | "tab" | "escape" | "pageUp" | "pageDown")
    }

    pub(crate) fn scrolls(&self) -> Option<Aim> {
        Some(match self.name {
            "pageUp" => Aim::Page(-1.0),
            "pageDown" => Aim::Page(1.0),
            "space" => Aim::Page(if self.modifiers & SHIFT != 0 { -1.0 } else { 1.0 }),
            "home" => Aim::Edge("top".into()),
            "end" => Aim::Edge("bottom".into()),
            _ => return None,
        })
    }

    pub(crate) fn goes_down(&self) -> Option<bool> {
        match self.name {
            "up" | "down" if self.is_plain() => Some(self.name == "down"),
            _ => None,
        }
    }

    pub(crate) fn static_name(&self) -> Option<&'static str> {
        NAMES.iter().copied().find(|n| *n == self.name)
    }

    pub(crate) fn is_plain(&self) -> bool {
        self.modifiers & (SHIFT | CONTROL | COMMAND | ALT) == 0
    }

    pub(crate) fn moves(&self) -> Option<&'static str> {
        let name = self.static_name().filter(|_| self.is_plain())?;
        matches!(name, "left" | "right" | "up" | "down" | "pageUp" | "pageDown" | "home" | "end").then_some(name)
    }

    pub(crate) fn reorders(&self) -> Option<&'static str> {
        let held = self.modifiers & (SHIFT | CONTROL | COMMAND | ALT);
        let name = self.static_name().filter(|_| held == SHIFT | ALT)?;
        matches!(name, "left" | "right" | "up" | "down").then_some(name)
    }

    pub(crate) fn held(&self) -> Value {
        let held = [(SHIFT, "shift"), (COMMAND, "cmd"), (ALT, "option"), (CONTROL, "ctrl")];
        let held = held.into_iter().filter(|m| self.modifiers & m.0 != 0);
        Value::list(held.map(|m| Value::String(Rc::from(m.1))).collect())
    }
}
