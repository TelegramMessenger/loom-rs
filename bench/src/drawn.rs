use std::fs;
use std::path::Path;

use loom_engine::ffi::{
    LOOM_VALUE_BOOL, LOOM_VALUE_INT, LOOM_VALUE_ITEMS, LOOM_VALUE_NONE, LOOM_VALUE_NUMBER, LOOM_VALUE_RECORD,
    LOOM_VALUE_STRING, LoomField, LoomString, LoomValue, LoomValueAs, LoomValueItems, LoomValueRecord,
};
use loom_page::{Value, json};
use loom_windows::Session;

use crate::scenario::{Script, Step, Steps};

const SCALE: f64 = 1.5;

#[derive(Default)]
struct Held {
    items: Vec<Box<[LoomValue]>>,
    fields: Vec<Box<[LoomField]>>,
}

fn string(text: &str) -> LoomString {
    LoomString { data: text.as_ptr().cast(), size: text.len() }
}

impl Held {
    fn list(&mut self, values: &[Value]) -> LoomValue {
        let items: Box<[LoomValue]> = values.iter().map(|v| self.value(v)).collect();
        let as_ = LoomValueAs { items: LoomValueItems { data: items.as_ptr(), size: items.len() } };
        self.items.push(items);
        LoomValue { kind: LOOM_VALUE_ITEMS, as_ }
    }

    fn value(&mut self, value: &Value) -> LoomValue {
        match value {
            Value::Bool(b) => LoomValue { kind: LOOM_VALUE_BOOL, as_: LoomValueAs { boolean: *b } },
            Value::Int(i) => LoomValue { kind: LOOM_VALUE_INT, as_: LoomValueAs { integer: *i } },
            Value::Double(d) => LoomValue { kind: LOOM_VALUE_NUMBER, as_: LoomValueAs { number: *d } },
            Value::String(s) => LoomValue { kind: LOOM_VALUE_STRING, as_: LoomValueAs { string: string(s) } },
            Value::List(list) => self.list(list),
            Value::Record(record) => {
                let fields: Box<[LoomField]> =
                    record.iter().map(|(k, v)| LoomField { name: string(k), value: self.value(v) }).collect();
                let as_ = LoomValueAs { record: LoomValueRecord { data: fields.as_ptr(), size: fields.len() } };
                self.fields.push(fields);
                LoomValue { kind: LOOM_VALUE_RECORD, as_ }
            }
            Value::Null | Value::LongList(_) => LoomValue { kind: LOOM_VALUE_NONE, as_: LoomValueAs { integer: 0 } },
        }
    }
}

pub struct Drawn {
    pub engine: Steps,
    pub apply: Steps,
    pub commit: Steps,
    pub together: Steps,
    pub opened: [f64; 3],
    pub visuals: usize,
    pub surfaces: usize,
}

struct Player<'a> {
    root: &'a Path,
    session: Session,
    now: f64,
    state: String,
    rows: Vec<Value>,
    shown: usize,
}

impl Player<'_> {
    fn show(&mut self, count: usize) -> Result<(), String> {
        let mut held = Held::default();
        let rows = self.rows.get(..count).ok_or("the file has fewer rows")?;
        self.session.set(&self.state, &held.list(rows))?;
        self.shown = count;
        self.session.update(self.now)
    }

    fn times(&mut self) -> [f64; 3] {
        [self.session.engine_seconds(), self.session.apply_seconds(), self.session.commit_seconds()]
    }

    fn play(&mut self, step: &Step) -> Result<[f64; 3], String> {
        match step.verb.as_str() {
            "long" => {
                let Some([path, count]) = step.value.as_list() else { return Err("no file of rows".into()) };
                let path = self.root.join(path.as_str().ok_or("no file")?);
                let text = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                let rows = json::read(&text, usize::MAX, 64, false);
                self.rows = rows.as_ref().and_then(Value::as_list).ok_or("the file isn't a list")?.to_vec();
                self.state = step.name.clone();
                self.show(count.as_int().ok_or("no count")? as usize)?;
            }
            "append" => self.show(self.shown + step.value.as_int().ok_or("no count")? as usize)?,
            "open" => {
                let count = self.shown;
                self.show(0)?;
                self.session.commit_seconds();
                self.show(count)?;
            }
            "scrollup" => {
                let by: f64 = step.name.parse().map_err(|_| "no distance")?;
                let index = self.session.scroll_index(0).ok_or("nothing to scroll")?;
                let at = self.session.scroll_at(index)?.0;
                self.session.scrolled(index, at - by)?;
            }
            "size" => {
                let width = step.name.parse().map_err(|_| "no width")?;
                self.session.resize(width, step.value.as_double().ok_or("no height")?)?;
                self.session.update(self.now)?;
            }
            verb => return Err(format!("can't draw {verb}")),
        }
        Ok(self.times())
    }
}

pub fn draw(root: &Path, script: &Script, rounds: usize, emoji: Option<&Path>) -> Result<Drawn, String> {
    loom_windows::set_settles(false);
    if let Some(file) = emoji {
        let folder = file.parent().ok_or("the font has no folder")?;
        let name = file.file_name().and_then(|n| n.to_str()).ok_or("the font has no name")?;
        loom_windows::use_fonts(folder, &[name])?;
        loom_windows::set_text_family("Segoe UI, Segoe UI Emoji");
    }
    let source = fs::read_to_string(root.join(&script.page)).map_err(|e| format!("{}: {e}", script.page))?;
    let mut parts: [Vec<Vec<u64>>; 4] = Default::default();
    let mut opened = [0.0; 3];
    let (mut visuals, mut surfaces) = (0, 0);
    for _ in 0..rounds {
        let mut setup = script.setup.iter();
        let size = setup.next().filter(|s| s.verb == "size").ok_or("the first step isn't a size")?;
        let width = size.name.parse().map_err(|_| "no width")?;
        let session = Session::open(&source, width, size.value.as_double().ok_or("no height")?, SCALE)?;
        let now = loom_windows::now();
        let mut player = Player { root, session, now, state: String::new(), rows: Vec::new(), shown: 0 };
        player.session.commit_seconds();
        for step in setup {
            opened = player.play(step)?;
        }
        let mut round: [Vec<u64>; 4] = Default::default();
        for _ in 0..script.runs {
            for step in &script.measured {
                let times = player.play(step)?.map(|s| (s * 1e9) as u64);
                for (part, time) in round.iter_mut().zip(times.into_iter().chain([times.iter().sum()])) {
                    part.push(time);
                }
            }
        }
        for (part, times) in parts.iter_mut().zip(round) {
            part.push(times);
        }
        (visuals, surfaces) = (player.session.visual_count(), player.session.surface_count());
    }
    let [engine, apply, commit, together] = parts.map(|p| Steps::of(&p));
    Ok(Drawn { engine, apply, commit, together, opened, visuals, surfaces })
}
