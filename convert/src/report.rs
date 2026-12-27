use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    Ask,
    Check,
    Info,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Note {
    pub file: String,
    pub line: u32,
    pub level: Level,
    pub reason: &'static str,
    pub what: String,
}

pub struct Paper<'a> {
    pub notes: &'a [Note],
    pub pages: usize,
    pub known: usize,
}

const SHOWN: usize = 12;
const ALIKE: usize = 5;

impl Paper<'_> {
    pub fn one(&self, is_all: bool) -> String {
        let mut out = String::new();
        for level in [Level::Ask, Level::Check, Level::Info].into_iter().take(if is_all { 3 } else { 2 }) {
            let notes: Vec<&Note> = self.notes.iter().filter(|note| note.level == level).collect();
            if notes.is_empty() {
                continue;
            }
            out += &format!("{}:\n", title(level));
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for note in &notes {
                let count = counts.entry(note.reason).or_default();
                *count += 1;
                if is_all || *count <= ALIKE {
                    out += &format!("  {}:{}  {}\n", note.file, note.line, note.what);
                }
            }
            for (reason, count) in counts.iter().filter(|(_, count)| !is_all && **count > ALIKE) {
                out += &format!("  and {} more: {reason} (--all lists them)\n", count - ALIKE);
            }
        }
        let quiet = self.notes.iter().filter(|note| note.level == Level::Info).count();
        if !is_all && quiet > 0 {
            out += &format!("{quiet} small differences that need nothing (--all lists them).\n");
        }
        if out.is_empty() { "Nothing left to do.\n".into() } else { out }
    }

    pub fn many(&self, is_all: bool) -> String {
        let mut files: BTreeMap<&str, usize> = BTreeMap::new();
        for note in self.notes.iter().filter(|note| note.level == Level::Ask) {
            *files.entry(&note.file).or_default() += 1;
        }
        let done = (self.pages - files.len()).saturating_sub(self.known);
        let word = if self.pages == 1 { "page" } else { "pages" };
        let mut out = format!("{} {word}: {done} converted, {} for a person.\n", self.pages, files.len());
        if self.known > 0 {
            out += &format!("Converted before, and left as they are: {}.\n", self.known);
        }
        for level in [Level::Ask, Level::Check, Level::Info] {
            let mut reasons: BTreeMap<&str, (usize, BTreeMap<&str, u32>)> = BTreeMap::new();
            for note in self.notes.iter().filter(|note| note.level == level) {
                let entry = reasons.entry(note.reason).or_default();
                entry.0 += 1;
                entry.1.entry(&note.file).or_insert(note.line);
            }
            if reasons.is_empty() {
                continue;
            }
            out += &format!("\n{}:\n", title(level));
            let mut sorted: Vec<_> = reasons.into_iter().collect();
            sorted.sort_by_key(|(reason, (count, _))| (std::cmp::Reverse(*count), *reason));
            for (reason, (count, files)) in sorted {
                let first = files.iter().next().map(|(file, line)| format!("{file}:{line}")).unwrap_or_default();
                let places = if files.len() == 1 { first } else { format!("{} files, first {first}", files.len()) };
                out += &format!("{count:>5}  {reason}  ({places})\n");
            }
        }
        if !files.is_empty() {
            let mut sorted: Vec<_> = files.into_iter().collect();
            sorted.sort_by_key(|(file, count)| (std::cmp::Reverse(*count), *file));
            out += "\nPages with the most to do:\n";
            for (file, count) in sorted.iter().take(SHOWN) {
                out += &format!("{count:>5}  {file}\n");
            }
            if sorted.len() > SHOWN {
                out += &format!("       and {} more\n", sorted.len() - SHOWN);
            }
        }
        if is_all {
            let mut places: BTreeMap<(Level, &str), Vec<&Note>> = BTreeMap::new();
            for note in self.notes.iter().filter(|note| note.level != Level::Ask) {
                places.entry((note.level, &note.what)).or_default().push(note);
            }
            let is_said_once =
                |notes: &[&Note]| notes.iter().map(|note| &note.file).collect::<BTreeSet<_>>().len() > ALIKE;
            places.retain(|_, notes| is_said_once(notes));
            if !places.is_empty() {
                out += "\nThe same in several files:\n";
            }
            for ((level, what), notes) in &places {
                let at: Vec<String> = notes.iter().map(|note| format!("{}:{}", note.file, note.line)).collect();
                out += &format!("       {}: {what}  ({})\n", title(*level), at.join(", "));
            }
            let mut last = None;
            for note in self.notes.iter().filter(|note| !places.contains_key(&(note.level, &note.what))) {
                if last.replace(&note.file) != Some(&note.file) {
                    out += &format!("\n{}\n", note.file);
                }
                out += &format!("{:>5}  {}: {}\n", note.line, title(note.level), note.what);
            }
        }
        out
    }
}

fn title(level: Level) -> &'static str {
    match level {
        Level::Ask => "To do",
        Level::Check => "To look at",
        Level::Info => "Needs nothing",
    }
}
