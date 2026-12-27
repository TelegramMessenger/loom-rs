use loom_page::pointer::{ALT, COMMAND, CONTROL, SHIFT};

pub const KEYS: [(&str, &str); 28] = [
    ("Enter", "return"),
    ("Space", "space"),
    ("Tab", "tab"),
    ("Escape", "escape"),
    ("Left", "left"),
    ("Right", "right"),
    ("Up", "up"),
    ("Down", "down"),
    ("PageUp", "pageUp"),
    ("PageDown", "pageDown"),
    ("Home", "home"),
    ("End", "end"),
    ("Backspace", "delete"),
    ("Delete", "forwardDelete"),
    ("Menu", "menu"),
    ("Insert", "insert"),
    ("F1", "f1"),
    ("F2", "f2"),
    ("F3", "f3"),
    ("F4", "f4"),
    ("F5", "f5"),
    ("F6", "f6"),
    ("F7", "f7"),
    ("F8", "f8"),
    ("F9", "f9"),
    ("F10", "f10"),
    ("F11", "f11"),
    ("F12", "f12"),
];

pub const MOD: &str = "Mod";
pub const HELD: [(&str, u32); 4] = [("Ctrl", CONTROL), ("Cmd", COMMAND), ("Alt", ALT), ("Shift", SHIFT)];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Press {
    pub key: String,
    pub modifiers: u32,
    pub has_mod: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyMistake {
    Unknown(String),
    OnlyHeld,
    Twice(String),
}

impl Press {
    pub fn read(text: &str) -> Result<Press, KeyMistake> {
        let (held, key) = match text.strip_suffix("++") {
            Some(held) => (Some(held), "+"),
            None if text == "+" => (None, text),
            None => text.rsplit_once('+').map_or((None, text), |(held, key)| (Some(held), key)),
        };
        let mut press = Press { key: String::new(), modifiers: 0, has_mod: false };
        for name in held.into_iter().flat_map(|held| held.split('+')) {
            let known = HELD.iter().find(|(held, _)| *held == name).map(|(_, bit)| *bit);
            let is_new = match known {
                Some(bit) => press.modifiers & bit == 0,
                None if name == MOD => !press.has_mod,
                None => return Err(KeyMistake::Unknown(name.into())),
            };
            if !is_new {
                return Err(KeyMistake::Twice(name.into()));
            }
            press.modifiers |= known.unwrap_or_default();
            press.has_mod |= known.is_none();
        }
        if key == MOD || HELD.iter().any(|(held, _)| *held == key) {
            return Err(KeyMistake::OnlyHeld);
        }
        press.key = of_engine(key).ok_or_else(|| KeyMistake::Unknown(key.into()))?;
        Ok(press)
    }

    pub fn written(&self) -> String {
        let is_held = |bit: u32| self.modifiers & bit != 0;
        let held = HELD.iter().filter(|(_, bit)| is_held(*bit)).map(|(name, _)| *name);
        let mut all: Vec<&str> = self.has_mod.then_some(MOD).into_iter().chain(held).collect();
        let upper = self.key.to_uppercase();
        let known = KEYS.iter().find(|(_, engine)| *engine == self.key).map(|(name, _)| *name);
        let is_same = of_engine(&upper).is_some_and(|key| key == self.key);
        all.push(known.unwrap_or(if is_same { &upper } else { &self.key }));
        all.join("+")
    }
}

fn of_engine(key: &str) -> Option<String> {
    if let Some((_, engine)) = KEYS.iter().find(|(name, _)| *name == key) {
        return Some((*engine).into());
    }
    let is_one = |text: &str| text.chars().count() == 1;
    let lower = key.to_lowercase();
    let is_key = is_one(key) && is_one(&lower) && !lower.contains(|c: char| c.is_control() || c.is_whitespace());
    is_key.then_some(lower)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_engine_knows_every_key() {
        let engine = include_str!("../../../page/src/keys.rs");
        let names = engine.split_once("= [").and_then(|(_, rest)| rest.split_once("];")).unwrap().0;
        let names: Vec<&str> = names.split('"').skip(1).step_by(2).collect();
        assert_eq!(names, KEYS.map(|(_, engine)| engine));
    }

    #[test]
    fn a_key_is_read_and_written() {
        let read = |text: &str| Press::read(text).map(|press| (press.key, press.modifiers, press.has_mod));
        assert_eq!(read("Escape"), Ok(("escape".into(), 0, false)));
        assert_eq!(read("Mod+f"), Ok(("f".into(), 0, true)));
        assert_eq!(read("Shift+Ctrl+Backspace"), Ok(("delete".into(), SHIFT | CONTROL, false)));
        for text in ["Mod+F", "Mod+Ctrl+Cmd+Alt+Shift+F12", "+", "Mod++", "?", "Ctrl+,", "7", "Alt+Ф", "ß", "ı"] {
            assert_eq!(Press::read(text).unwrap().written(), text);
        }
    }

    #[test]
    fn a_key_that_is_written_wrong_is_named() {
        let unknown = |text: &str, name: &str| {
            assert_eq!(Press::read(text), Err(KeyMistake::Unknown(name.into())), "{text}");
        };
        unknown("Crtl+F", "Crtl");
        unknown("Mod+Esc", "Esc");
        unknown("escape", "escape");
        unknown("", "");
        unknown("Mod+", "");
        unknown("+F", "");
        unknown("Mod+ ", " ");
        unknown("İ", "İ");
        assert_eq!(Press::read("Mod+Shift"), Err(KeyMistake::OnlyHeld));
        assert_eq!(Press::read("Alt+Mod+Alt+F"), Err(KeyMistake::Twice("Alt".into())));
    }
}
