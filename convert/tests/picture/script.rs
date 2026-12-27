use std::collections::HashMap;

use loom_page::{Value, json};

use super::shown::{Shown, plain};

pub struct Line {
    pub text: String,
    verb: String,
    name: String,
    value: Value,
}

pub struct Script {
    pub page: String,
    pub returns: HashMap<String, Value>,
    pub size: (f64, f64),
    pub steps: Vec<Line>,
}

const PLAYED: [&str; 13] =
    ["send", "tap", "move", "set", "time", "wait", "deliver", "answer", "fail", "long", "rows", "scroll", "size"];

impl Script {
    pub fn read(text: &str) -> Option<Script> {
        let mut script =
            Script { page: String::new(), returns: HashMap::new(), size: (400.0, 600.0), steps: Vec::new() };
        for text in text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
            let mut parts = text.splitn(3, ' ');
            let (verb, name) = (parts.next()?.to_owned(), parts.next().unwrap_or("").to_owned());
            let rest = parts.next().unwrap_or("");
            let value = match rest {
                "" => Value::Null,
                rest => json::read(rest.as_bytes(), usize::MAX, 64, false)?,
            };
            match verb.as_str() {
                "page" => script.page = name,
                "returns" => _ = script.returns.insert(plain(&name), value),
                "size" if script.steps.is_empty() => script.size = (name.parse().ok()?, value.as_double()?),
                "check" | "runs" | "measure" => {}
                verb if PLAYED.contains(&verb) => {
                    script.steps.push(Line { text: text.to_owned(), verb: verb.to_owned(), name, value });
                }
                _ => return None,
            }
        }
        Some(script)
    }
}

impl Line {
    pub fn play(&self, page: &mut Shown) -> Result<(), String> {
        let number = || self.name.parse::<f64>().map_err(|_| format!("no number in {}", self.text));
        let count = || self.value.as_int().ok_or(format!("no count in {}", self.text));
        match self.verb.as_str() {
            "send" => page.send(&self.name, self.value.as_list().unwrap_or(&[])),
            "tap" => page.tap(&self.name),
            "move" => page.move_row(&self.name, count()? as u64),
            "set" => page.set(&self.name, self.value.clone()),
            "time" | "wait" => {
                page.wait(number()?);
                Ok(())
            }
            "deliver" => page.deliver(&self.name, self.value.clone()),
            "answer" => page.answer(&self.name, Ok(self.value.clone())),
            "fail" => page.answer(&self.name, Err(self.value.clone())),
            "long" => page.long(&self.name, count()? as u64),
            "rows" => page.rows(&self.name, count()?),
            "scroll" => page.scroll(number()?),
            _ => {
                page.resize(number()?, self.value.as_double().unwrap_or(600.0));
                Ok(())
            }
        }
    }
}
