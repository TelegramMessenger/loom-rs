use std::collections::HashSet;
use std::ops::Range;
use std::path::{Path, PathBuf};

use loom_compiler::next::check::{Answer, Offer, What, ask};
use loom_compiler::next::files::Files as Loaded;
use loom_compiler::next::table::{self, WORDS};

use crate::check::with_options;
use crate::project::{Files, Project};

mod half;

use half::{
    Half, Made, Open, Scan, blank, declares, first_mistake, is_in_switch, is_part, last_word, line_of, mended_whole,
    repaired,
};

const MARKER: &str = "〇";
const DECLARATIONS: [&str; 8] = ["component", "type", "enum", "func", "let", "import", "extern", "environment"];
const NEVER_INSIDE: [&str; 4] = ["component", "type", "enum", "import"];
const OTHER_DECLARATIONS: [&str; 5] = ["async", "public", "layout", "look", "test"];
const LATER_WORDS: [(&str, &str); 7] = [
    ("from", " a()"),
    ("in", " [] { Text(\"\") }"),
    ("key", " 0 { Text(\"\") }"),
    ("key", " 0"),
    ("else", " {}"),
    ("else", " { Text(\"\") }"),
    ("catch", " {}"),
];
const SWITCH_WORDS: [(&str, &str); 7] = [
    ("case", " .a: Text(\"\")\n"),
    ("case", " .a: 0\n"),
    ("case", " .a:\n"),
    ("else", ": Text(\"\")\n"),
    ("else", ": 0\n"),
    ("else", ":\n"),
    ("else", ": 0"),
];
const LINE_WORDS: [&str; 2] = ["else", "catch"];
const WORDS_AFTER: [(&str, &str, &str); 8] = [
    ("else", "if", " 0 {}"),
    ("else", "if", " 0 { Text(\"\") }"),
    ("public", "func", " a() {}"),
    ("public", "async", " func a() {}"),
    ("async", "func", " a() {}"),
    ("async", "func", " a() -> int\n"),
    ("exclusive", "on", " a() {}"),
    ("latest", "on", " a() {}"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Text = 1,
    Modifier = 2,
    Function = 3,
    Field = 5,
    Name = 6,
    View = 7,
    Module = 9,
    Argument = 10,
    Keyword = 14,
    Value = 20,
    Type = 22,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub label: String,
    pub icon: Icon,
    pub detail: String,
    pub notes: String,
}

pub struct Around<'a> {
    files: &'a Files,
    project: &'a Project,
    path: &'a Path,
    source: &'a str,
}

struct Asked {
    loaded: Loaded,
    answer: Answer,
    own: Range<usize>,
    made: Made,
    added: isize,
}

fn declarations(text: &str) -> Vec<Range<usize>> {
    let is_whole = first_mistake(text).is_none();
    let mut starts = vec![0];
    let mut scan = Scan::default();
    let mut at = 0;
    let mut last = "";
    for line in text.split_inclusive('\n') {
        let word = line.split(|c: char| !c.is_alphanumeric()).next().unwrap_or_default();
        let is_code = !matches!(scan.inside(), Some(Open::Raw | Open::Comment));
        let is_after_one = last.is_empty() || last.starts_with(['}', ' ', '\t', '/']);
        let begins = DECLARATIONS.contains(&word) || OTHER_DECLARATIONS.contains(&word);
        if is_code && begins && (scan.open.is_empty() || !is_whole && (is_after_one || NEVER_INSIDE.contains(&word))) {
            starts.push(at);
            scan = Scan::default();
        }
        let end = at + line.len();
        while at < end {
            at += scan.step(text, at);
        }
        if !line.trim().is_empty() {
            last = line;
        }
    }
    starts.dedup();
    let ends = starts.iter().skip(1).copied().chain([text.len()]);
    starts.iter().copied().zip(ends).map(|(start, end)| start..end).collect()
}

fn is_after_a_dot(before: &str) -> bool {
    before.trim_end().ends_with('.')
}

fn words_that_fit(half: &Half, among: impl IntoIterator<Item = (&'static str, &'static str)>) -> Vec<Item> {
    let fits = half.fits();
    let mut names: Vec<&str> = Vec::new();
    for (name, after) in among {
        if !names.contains(&name) && fits(name, after) {
            names.push(name);
        }
    }
    names.into_iter().map(|name| self::word(name, "")).collect()
}

fn byte_of(text: &str, offset: u64) -> usize {
    let mut units = 0;
    let is_there = |(_, c): &(usize, char)| {
        let found = units >= offset;
        units += c.len_utf16() as u64;
        found
    };
    text.char_indices().find(is_there).map_or(text.len(), |(at, _)| at)
}

fn units(text: &str, byte: usize) -> u64 {
    text.get(..byte).unwrap_or(text).encode_utf16().count() as u64
}

fn offered(offer: &Offer) -> Item {
    let icon = match offer.what {
        What::View | What::Component => Icon::View,
        What::Modifier => Icon::Modifier,
        What::Function | What::Event => Icon::Function,
        What::Value => Icon::Name,
        What::Field | What::Slot => Icon::Field,
        What::Case => Icon::Value,
        What::Type => Icon::Type,
        What::Argument => Icon::Argument,
        What::Space => Icon::Module,
        What::Word => Icon::Keyword,
        What::Text => Icon::Text,
    };
    let whole = |text: &str| if text.contains(MARKER) { String::new() } else { text.to_owned() };
    Item { label: offer.name.clone(), icon, detail: whole(&offer.signature), notes: whole(&offer.says) }
}

fn word(name: &str, says: &str) -> Item {
    Item { label: name.to_owned(), icon: Icon::Keyword, detail: String::new(), notes: says.to_owned() }
}

fn modifier(item: Item) -> Item {
    let says = table::modifier(&item.label).map_or("", |entry| entry.says);
    Item { icon: Icon::Modifier, notes: says.to_owned(), ..item }
}

fn extern_words(is_in_library: bool) -> Vec<Item> {
    let kinds = WORDS.iter().filter_map(|word| Some((word.name.strip_prefix("extern ")?, word.says)));
    let is_name = |name: &str| loom_compiler::next::syntax::AppName::named(name).is_some();
    let kinds = kinds.filter(|(name, _)| !(is_in_library && is_name(name)));
    let library = (!is_in_library).then(|| word("library", ""));
    kinds.map(|(name, says)| word(name, says)).chain(library).collect()
}

impl<'a> Around<'a> {
    pub fn new(files: &'a Files, path: &'a Path, source: &'a str, project: &'a Project) -> Around<'a> {
        Around { files, project, path, source }
    }

    pub fn complete(&self, offset: u64) -> (u64, Vec<Item>) {
        let at = byte_of(self.source, offset);
        let word = self.word(at);
        let (start, items) = self.offered(at, &word);
        (units(self.source, start), items)
    }

    fn offered(&self, at: usize, word: &Range<usize>) -> (usize, Vec<Item>) {
        let nothing = (word.start, Vec::new());
        let all = declarations(self.source);
        let Some(own) = all.iter().rfind(|own| own.start <= word.start) else { return nothing };
        let text = &self.source[own.clone()];
        let scan = Scan::until(text, word.start - own.start);
        match scan.inside() {
            _ if scan.is_too_deep() => return nothing,
            Some(Open::Line | Open::Comment | Open::Raw) => return nothing,
            Some(Open::Text) => {
                let start = own.start + scan.open.last().map_or(0, |(_, start)| *start);
                return (start + 1, self.in_text(start, at));
            }
            _ => {}
        }
        let before = &self.source[..word.start];
        let is_number = self.source[word.clone()].starts_with(|c: char| c.is_ascii_digit());
        if is_number || before.ends_with('#') {
            return nothing;
        }
        let line = &before[line_of(before, before.len())];
        if scan.open.is_empty() && line.trim().is_empty() {
            let mut words: Vec<Item> = DECLARATIONS.iter().map(|name| self::word(name, "")).collect();
            words.extend(WORDS.iter().filter(|known| known.name == "test").map(|known| self::word("test", known.says)));
            return (word.start, words);
        }
        let is_library = scan.open.len() == 1 && {
            let head = text[..scan.open[0].1].trim_end();
            head[line_of(head, head.len())].trim_start().starts_with("extern library")
        };
        let begins = line.trim().is_empty() || line.trim_end().ends_with(['{', ';']);
        if is_library && begins || line.trim() == "extern" {
            return (word.start, extern_words(is_library));
        }
        let place = word.start - own.start..word.end - own.start;
        let half = Half::new(text, &place);
        let last = last_word(line);
        let after = WORDS_AFTER.iter().filter(|(word, ..)| *word == last).map(|(_, name, after)| (*name, *after));
        let items = words_that_fit(&half, after);
        if !items.is_empty() {
            return (word.start, items);
        }
        let is_in_switch = is_in_switch(text, &scan);
        let is_after_a_dot = is_after_a_dot(before);
        let is_first = line.trim().is_empty();
        let mut items = Vec::new();
        if is_in_switch && !is_after_a_dot {
            items.extend(words_that_fit(&half, SWITCH_WORDS));
        }

        if !is_first && !is_after_a_dot && !half.is_in_values() {
            items.extend(words_that_fit(&half, LATER_WORDS));
        }
        let lead = if is_in_switch && last == "case" { "." } else { "" };
        let asked = self.ask(word, lead, MARKER);
        if let Some(asked) = &asked {
            let known = asked.answer.items.iter().filter(|offer| !offer.name.contains(MARKER)).map(offered);
            items.extend(known.map(|item| Item { label: format!("{lead}{}", item.label), ..item }));
        } else if is_after_a_dot && half.is_after_a_loop() {
            items.extend(words_that_fit(&half, [("onMove", " {}")]).into_iter().map(modifier));
        }
        if is_first {
            let later = LATER_WORDS.into_iter().filter(|(name, _)| LINE_WORDS.contains(name));
            items.extend(words_that_fit(&half, later));
        }
        let mut seen = HashSet::new();
        items.retain(|item| item.icon != Icon::Keyword || seen.insert(item.label.clone()));
        (word.start, items)
    }

    fn in_text(&self, start: usize, at: usize) -> Vec<Item> {
        let mut scan = Scan::default();
        let mut end = start + scan.step(self.source, start);
        while end < self.source.len() && !scan.open.is_empty() && !self.source[end..].starts_with(['\n', '\r']) {
            end += scan.step(self.source, end);
        }
        let (whole, written) = match scan.open.is_empty() {
            true => (start..end, self.source[start..end].to_owned()),
            false => (start..at, format!("{}\"", &self.source[start..at])),
        };
        let Some(asked) = self.ask(&whole, "", &written) else { return Vec::new() };
        let mut items: Vec<Item> = asked.answer.items.iter().map(offered).collect();
        if asked.answer.is_app_text {
            for (key, text) in self.project.keys() {
                match items.iter_mut().find(|item| item.label == key) {
                    Some(item) => item.detail = text,
                    None => items.push(Item { label: key, icon: Icon::Text, detail: text, notes: String::new() }),
                }
            }
        }
        items
    }

    pub fn hover(&self, offset: u64) -> Option<(String, u64, u64)> {
        let (word, asked) = self.known(offset)?;
        let name = &self.source[word.clone()];
        let offer = asked.answer.about(name)?;
        let is_here = offer.place.is_some_and(|place| place.file == 0 && place.start as usize == word.start);
        if is_here && !asked.made.keeps_line {
            return None;
        }
        let code = if offer.signature.is_empty() { name } else { &offer.signature };
        let says = if offer.says.is_empty() { String::new() } else { format!("\n\n{}", offer.says) };
        let place = (units(self.source, word.start), units(self.source, word.end));
        Some((format!("```loom\n{code}\n```{says}"), place.0, place.1))
    }

    pub fn definition(&self, offset: u64) -> Option<(PathBuf, u64, u64)> {
        let (word, asked) = self.known(offset)?;
        let place = asked.answer.about(&self.source[word.clone()])?.place?;
        let file = asked.loaded.get(place.file)?;
        if place.file != 0 {
            let start = units(&file.text, place.start as usize);
            return Some((PathBuf::from(&file.id), start, units(&file.text, place.end as usize)));
        }
        let moved = |at: u32| {
            let at = at as usize;
            let own_end = asked.own.end.saturating_add_signed(asked.added);
            let added = if at <= word.end {
                0
            } else if at < own_end {
                asked.made.shift
            } else {
                asked.added
            };
            at.saturating_add_signed(-added)
        };
        let (start, end) = (moved(place.start), moved(place.end));
        Some((self.path.to_path_buf(), units(self.source, start), units(self.source, end)))
    }

    fn known(&self, offset: u64) -> Option<(Range<usize>, Asked)> {
        let at = byte_of(self.source, offset);
        let (word, whole) = self.text(at).unwrap_or_else(|| (self.word(at), self.word(at)));
        let name = Some(&self.source[word.clone()]).filter(|name| !name.is_empty())?;
        let asked = self.ask(&whole, "", &self.source[whole.clone()])?;
        (!declares(&asked.made.lost, name)).then_some((word, asked))
    }

    fn text(&self, at: usize) -> Option<(Range<usize>, Range<usize>)> {
        let own = declarations(self.source).into_iter().rfind(|own| own.start <= at)?;
        let scan = Scan::until(&self.source[own.clone()], at - own.start);
        let start = scan.open.last().filter(|(open, _)| *open == Open::Text).map(|(_, start)| own.start + start)?;
        let end = at + self.source[at..].find(['"', '\n', '\\'])?;
        let inside = start + 1..end;
        let is_plain = self.source[end..].starts_with('"') && !self.source[inside.clone()].contains('\\');
        is_plain.then_some((inside, start..end + 1))
    }

    fn word(&self, at: usize) -> Range<usize> {
        let before: usize = self.source[..at].chars().rev().take_while(|c| is_part(*c)).map(char::len_utf8).sum();
        let after: usize = self.source[at..].chars().take_while(|c| is_part(*c)).map(char::len_utf8).sum();
        at - before..at + after
    }

    fn ask(&self, word: &Range<usize>, lead: &str, marker: &str) -> Option<Asked> {
        let all = declarations(self.source);
        let own = all.iter().rposition(|own| own.start <= word.start)?;
        if Scan::until(&self.source[all[own].start..], word.start - all[own].start).is_too_deep() {
            return None;
        }
        let mut made = String::new();
        let mut lost = String::new();
        let mut found = None;
        let mut added = 0;
        for (i, one) in all.iter().enumerate() {
            let text = &self.source[one.clone()];
            if i == own {
                let word = word.start - one.start..word.end - one.start;
                let own = repaired(text, &word, &format!("{lead}{marker}"))?;
                made += &own.text;
                if !own.text.ends_with('\n') {
                    made.push('\n');
                }
                added = (made.len() - one.start) as isize - one.len() as isize;
                found = Some(own);
            } else if first_mistake(text).is_none() {
                made += text;
            } else if let Some((mended, taken)) = mended_whole(text) {
                made += &mended;
                lost += &taken;
            } else {
                made += &blank(text);
                lost += text;
            }
        }
        let mut found = found?;
        found.lost += &lost;
        let start = word.start + lead.len();
        let (start, end) = (start as u32, (start + marker.len()) as u32);
        let (loaded, answer) =
            with_options(self.files, self.project, self.path, |options| ask(&made, options, start, end));
        Some(Asked { loaded, answer, own: all[own].clone(), made: found, added })
    }
}

#[cfg(test)]
mod tests;
