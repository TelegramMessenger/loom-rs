use std::rc::Rc;

use crate::layout::Aim;
use crate::pointer::{ALT, COMMAND, CONTROL, SHIFT};
use crate::value::Value;

const NAMES: [&str; 15] = [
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
}

pub(crate) fn bit(name: &str) -> Option<u64> {
    let at = match (NAMES.iter().position(|n| *n == name), name.as_bytes()) {
        (Some(at), _) => at,
        (None, &[c @ b'a'..=b'z']) => NAMES.len() + usize::from(c - b'a'),
        (None, &[c @ b'0'..=b'9']) => NAMES.len() + 26 + usize::from(c - b'0'),
        _ => return None,
    };
    Some(1 << at)
}

impl Key<'_> {
    fn types(&self) -> bool {
        self.name.len() == 1 && self.modifiers & (CONTROL | COMMAND) == 0
    }

    pub(crate) fn is_for_page(&self, takes_tab: bool) -> bool {
        !self.types() && self.name != "menu" && (takes_tab || self.name != "tab")
    }

    pub(crate) fn is_for_field(&self) -> bool {
        match self.name.len() {
            1 => !self.types(),
            _ => matches!(self.name, "up" | "down" | "tab" | "escape" | "pageUp" | "pageDown"),
        }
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

    pub(crate) fn held(&self) -> Value {
        let held = [(SHIFT, "shift"), (COMMAND, "cmd"), (ALT, "option"), (CONTROL, "ctrl")];
        let held = held.into_iter().filter(|m| self.modifiers & m.0 != 0);
        Value::list(held.map(|m| Value::String(Rc::from(m.1))).collect())
    }
}
