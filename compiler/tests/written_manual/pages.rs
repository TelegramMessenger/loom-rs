use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

static TURN: Mutex<()> = Mutex::new(());

pub fn turn() -> MutexGuard<'static, ()> {
    TURN.lock().unwrap_or_else(|failed| failed.into_inner())
}

pub fn manual() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../manual-next")
}

pub struct Page {
    pub path: PathBuf,
    pub text: String,
}

impl Page {
    pub fn name(&self) -> String {
        self.path.strip_prefix(manual()).unwrap().display().to_string().replace('\\', "/")
    }

    pub fn save(&self) {
        write(&self.path, &self.text);
    }
}

pub fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default().replace("\r\n", "\n")
}

pub fn write(path: &Path, text: &str) {
    let known = fs::read_to_string(path).unwrap_or_default();
    let text = if known.contains("\r\n") { text.replace('\n', "\r\n") } else { text.to_owned() };
    if text != known {
        let whole = path.with_extension("whole");
        fs::write(&whole, text).unwrap();
        fs::rename(&whole, path).unwrap();
    }
}

fn find(folder: &Path, extension: &str, found: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            find(&path, extension, found);
        } else if path.extension().is_some_and(|known| known == extension) {
            found.push(path);
        }
    }
}

pub fn files(extension: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    find(&manual(), extension, &mut found);
    found
}

pub fn pages() -> Vec<Page> {
    files("md").into_iter().map(|path| Page { text: read(&path), path }).collect()
}

pub struct Fence<'a> {
    pub kind: &'a str,
    pub line: usize,
    pub body: std::ops::Range<usize>,
}

pub fn fences(text: &str) -> Vec<Fence<'_>> {
    let mut found = Vec::new();
    let mut open: Option<(&str, usize, usize)> = None;
    let mut at = 0;
    for (number, line) in text.split_inclusive('\n').enumerate() {
        if let Some(kind) = line.strip_prefix("```") {
            open = match open {
                Some((kind, line, start)) => {
                    found.push(Fence { kind, line, body: start..at });
                    None
                }
                None => Some((kind.trim_end(), number + 1, at + line.len())),
            };
        }
        at += line.len();
    }
    assert!(open.is_none(), "a block without an end");
    found
}
