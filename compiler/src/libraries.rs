use std::collections::{BTreeMap, HashMap};
use std::ops::RangeInclusive;

use loom_page::PropKey;
use loom_page::{Value, json};

use crate::features::{self, Kind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FunctionKind {
    Pure,
    Action,
    Source,
    Async,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    pub name: String,
    pub parameters: Vec<String>,
    pub optional: usize,
    pub kind: FunctionKind,
    pub waits: bool,
}

impl Function {
    pub fn arity(&self) -> RangeInclusive<usize> {
        self.parameters.len() - self.optional..=self.parameters.len()
    }

    pub fn signature(&self) -> String {
        let first_optional = self.parameters.len() - self.optional;
        let params: Vec<String> = self
            .parameters
            .iter()
            .enumerate()
            .map(|(i, p)| if i >= first_optional { format!("{p}?") } else { p.clone() })
            .collect();
        format!("{}({})", self.name, params.join(", "))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Library {
    pub name: String,
    pub summary: String,
    pub functions: Vec<Function>,
    /// Modifiers of the app's own: the item carries their values to the app, which decides what they do.
    pub modifiers: Vec<Function>,
}

impl Library {
    /// Reads a library manifest, the JSON that Swift Loom's `loomc export-profile` writes.
    pub fn from_json(text: &str) -> Result<Library, String> {
        let value = json::read(text.as_bytes(), 1 << 20, 8, false).ok_or("a library manifest must be JSON")?;
        let text = |v: Option<&Value>, what: &str| {
            v.and_then(Value::as_str).map(str::to_owned).ok_or(format!("{what} must be text"))
        };
        let record = value.as_record().ok_or("a library manifest is a JSON object")?;
        let name = text(record.get("name"), "name")?;
        let summary = text(record.get("summary"), "summary").unwrap_or_default();
        let mut functions = Vec::new();
        for f in record.get("functions").and_then(Value::as_list).ok_or("functions must be a list")? {
            let f = f.as_record().ok_or("each function is a JSON object")?;
            let function_name = text(f.get("name"), "a function's name")?;
            let parameters = f
                .get("parameters")
                .and_then(Value::as_list)
                .ok_or(format!("{function_name}: parameters must be a list"))?
                .iter()
                .map(|p| p.as_str().map(str::to_owned).ok_or(format!("{function_name}: parameters are text")))
                .collect::<Result<Vec<_>, _>>()?;
            let optional =
                f.get("optional").and_then(Value::as_int).unwrap_or(0).clamp(0, parameters.len() as i64) as usize;
            let kind = match f.get("kind").and_then(Value::as_str) {
                Some("source") => FunctionKind::Source,
                Some("action") => FunctionKind::Action,
                Some("async") => FunctionKind::Async,
                _ => FunctionKind::Pure,
            };
            let prefix = format!("{name}.");
            let full = if function_name.starts_with(&prefix) { function_name } else { prefix + &function_name };
            let waits = matches!(f.get("timeout"), Some(Value::Null));
            functions.push(Function { name: full, parameters, optional, kind, waits });
        }
        let mut modifiers = Vec::new();
        for m in record.get("modifiers").and_then(Value::as_list).unwrap_or_default() {
            let m = m.as_record().ok_or("each modifier is a JSON object")?;
            let modifier_name = text(m.get("name"), "a modifier's name")?;
            if features::find(Kind::Modifier, &modifier_name).is_some() || PropKey::named(&modifier_name).is_some() {
                return Err(format!(".{modifier_name} is a modifier of the language"));
            }
            let parameters = match m.get("parameters") {
                None => Vec::new(),
                Some(list) => list
                    .as_list()
                    .ok_or(format!("{modifier_name}: parameters must be a list"))?
                    .iter()
                    .map(|p| p.as_str().map(str::to_owned).ok_or(format!("{modifier_name}: parameters are text")))
                    .collect::<Result<Vec<_>, _>>()?,
            };
            let optional =
                m.get("optional").and_then(Value::as_int).unwrap_or(0).clamp(0, parameters.len() as i64) as usize;
            modifiers.push(Function {
                name: modifier_name,
                parameters,
                optional,
                kind: FunctionKind::Pure,
                waits: false,
            });
        }
        Ok(Library { name, summary, functions, modifiers })
    }
}

#[derive(Clone, Debug, Default)]
pub struct Libraries {
    libraries: BTreeMap<String, Library>,
    functions: HashMap<String, Function>,
    async_functions: HashMap<String, Function>,
}

const UI: &str = include_str!("../libraries/ui.json");

const STANDARD: [&str; 12] = [
    include_str!("../libraries/format.json"),
    include_str!("../libraries/text.json"),
    include_str!("../libraries/time.json"),
    include_str!("../libraries/motion.json"),
    include_str!("../libraries/p2d.json"),
    include_str!("../libraries/g3d.json"),
    include_str!("../libraries/audio.json"),
    include_str!("../libraries/events.json"),
    include_str!("../libraries/journal.json"),
    include_str!("../libraries/scroll.json"),
    include_str!("../libraries/haptic.json"),
    UI,
];

impl Libraries {
    /// The libraries every page may import: Swift Loom's standard ones, as its compiler declares them.
    pub fn standard() -> Libraries {
        let mut out = Libraries::default();
        for text in STANDARD {
            out.declare(Library::from_json(text).expect("the standard libraries are valid manifests"));
        }
        out
    }

    pub fn declare(&mut self, mut library: Library) {
        if library.name == "ui" {
            let engine = Library::from_json(UI).expect("the standard libraries are valid manifests");
            library.functions.retain(|f| engine.functions.iter().all(|e| e.name != f.name));
            library.functions.extend(engine.functions);
        }
        if let Some(old) = self.libraries.get(&library.name) {
            for f in &old.functions {
                if f.kind == FunctionKind::Async {
                    self.async_functions.remove(&f.name);
                    if self.functions.get(&f.name).is_some_and(|g| g.kind == FunctionKind::Async) {
                        self.functions.remove(&f.name);
                    }
                } else {
                    self.functions.remove(&f.name);
                }
            }
        }
        for f in &library.functions {
            if f.kind == FunctionKind::Async {
                self.async_functions.insert(f.name.clone(), f.clone());
                self.functions.entry(f.name.clone()).or_insert_with(|| f.clone());
            } else {
                self.functions.insert(f.name.clone(), f.clone());
            }
        }
        self.libraries.insert(library.name.clone(), library);
    }

    pub fn has_library(&self, name: &str) -> bool {
        self.libraries.contains_key(name)
    }

    /// The modifier of the app's own that one of these libraries declares under that name.
    pub fn modifier<'a>(&'a self, name: &str, mut imported: impl FnMut(&str) -> bool) -> Option<&'a Function> {
        self.libraries.values().filter(|l| imported(&l.name)).find_map(|l| l.modifiers.iter().find(|m| m.name == name))
    }

    pub fn function(&self, name: &str) -> Option<&Function> {
        self.functions.get(name)
    }

    pub fn function_of_kind(&self, name: &str, kind: FunctionKind) -> Option<&Function> {
        if kind == FunctionKind::Async {
            return self.async_functions.get(name);
        }
        self.functions.get(name).filter(|f| f.kind == kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_declares_modifiers_of_the_app_s_own() {
        let text = r#"{"name": "look", "functions": [], "modifiers": [{"name": "ripple", "parameters": ["color"], "optional": 1}]}"#;
        let mut libraries = Libraries::standard();
        libraries.declare(Library::from_json(text).unwrap());
        let ripple = libraries.modifier("ripple", |l| l == "look").unwrap();
        assert_eq!((ripple.arity(), ripple.signature()), (0..=1, "ripple(color?)".into()));
        assert!(libraries.modifier("ripple", |_| false).is_none(), "only when the page imports it");
        for taken in ["padding", "opacity", "hoverColor", "onTap"] {
            let text = format!(r#"{{"name": "look", "functions": [], "modifiers": [{{"name": "{taken}"}}]}}"#);
            assert_eq!(Library::from_json(&text), Err(format!(".{taken} is a modifier of the language")));
        }
    }

    #[test]
    fn the_standard_libraries_load() {
        let libraries = Libraries::standard();
        let tick = libraries.function_of_kind("time.tick", FunctionKind::Source).unwrap();
        assert_eq!(tick.arity(), 1..=4);
        assert!(libraries.has_library("journal") && !libraries.has_library("app"));
    }

    #[test]
    fn the_app_s_ui_keeps_the_engine_s_functions() {
        let text = r#"{"name": "ui", "functions": [{"name": "pass", "parameters": ["key"]}, {"name": "menu", "parameters": []}]}"#;
        let mut libraries = Libraries::standard();
        libraries.declare(Library::from_json(text).unwrap());
        let pass = libraries.function_of_kind("ui.pass", FunctionKind::Action).unwrap();
        assert_eq!(pass.arity(), 0..=0);
        assert!(libraries.function("ui.menu").is_some());
    }

    #[test]
    fn functions_take_their_library_name() {
        let text = r#"{"name": "host", "summary": "", "functions": [{"name": "share", "parameters": ["text", "title"], "optional": 1, "kind": "action"}]}"#;
        let library = Library::from_json(text).unwrap();
        assert_eq!(library.functions[0].name, "host.share");
        assert_eq!(library.functions[0].signature(), "host.share(text, title?)");
    }
}
