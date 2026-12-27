use std::sync::Arc;
use std::time::{Duration, Instant};

use loom_compiler::ModuleSource;
use loom_compiler::next::Options;
use loom_compiler::next::check::check;
use loom_compiler::next::checked::Page;
use loom_compiler::next::files::Files;
use loom_compiler::next::mistake::Mistake;
use loom_compiler::next::output;
use loom_page::file;
use loom_page::view::{Logic, View};

use crate::checked::valid;
use crate::quick::quick;
use crate::support::example;

const THREADS: usize = 4;
const LONGEST: Duration = Duration::from_secs(2);
const PAGES: [(&str, &str); 8] = [
    ("first", "Counter"),
    ("counter", "Counter"),
    ("tasks", "Tasks"),
    ("settings", "Settings"),
    ("people", "People"),
    ("recipes", "Cook"),
    ("weather", "Weather"),
    ("album", "Album"),
];
const WORDS: [&str; 60] = [
    "nil",
    "true",
    "false",
    "0",
    "1",
    "1.5",
    "50%",
    "2px",
    "#fff",
    "\"\"",
    "\"a\"",
    "[]",
    "[:]",
    "[1]",
    "[nil]",
    ".all",
    ".white",
    ".zero",
    ".none",
    ".up(1)",
    "id",
    "name",
    "int",
    "string",
    "bool",
    "number",
    "color",
    "paint",
    "date",
    "int?",
    "[int]",
    "count",
    "map",
    "filter",
    "at",
    "append",
    "remove",
    "toggle",
    "max",
    "sleep(1)",
    "all",
    "race",
    "env.theme",
    "x => x",
    "x => x.id",
    "content",
    "slot",
    "public func",
    "once(0)",
    "switch",
    "Text",
    "VStack",
    "List",
    "Button",
    "Segments",
    "Option",
    "Span",
    "padding",
    "font",
    "onTap",
];

struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

fn is_in_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn words(text: &str) -> Vec<(usize, usize)> {
    let mut words = Vec::new();
    let mut start = None;
    for (at, c) in text.char_indices().chain([(text.len(), ' ')]) {
        match (start, is_in_word(c)) {
            (None, true) => start = Some(at),
            (Some(from), false) => {
                words.push((from, at));
                start = None;
            }
            _ => {}
        }
    }
    words
}

fn brackets(text: &str) -> Vec<(usize, usize)> {
    let mut open = Vec::new();
    let mut pairs = Vec::new();
    for (at, c) in text.char_indices() {
        match c {
            '(' | '[' | '{' => open.push(at),
            ')' | ']' | '}' => pairs.extend(open.pop().map(|start| (start, at + 1))),
            _ => {}
        }
    }
    pairs
}

fn lines(text: &str) -> Vec<(usize, usize)> {
    let mut start = 0;
    let ends = text.split_inclusive('\n').map(|line| {
        start += line.len();
        (start - line.len(), start)
    });
    ends.collect()
}

fn change(text: &str, others: &[String], random: &mut Random) -> String {
    let mut text = text.to_owned();
    for _ in 0..1 + random.below(3) {
        let words = words(&text);
        if words.is_empty() {
            return text;
        }
        let (start, end) = *random.pick(&words);
        match random.below(9) {
            0 | 1 => text.replace_range(start..end, random.pick(&WORDS)),
            2 | 3 => {
                let (from, to) = *random.pick(&words);
                let word = text[from..to].to_owned();
                text.replace_range(start..end, &word);
            }
            4 => {
                let other = random.pick(others);
                let all = self::words(other);
                let (from, to) = *random.pick(&all);
                text.replace_range(start..end, &other[from..to]);
            }
            5 | 6 => {
                let pairs = brackets(&text);
                let ((start, end), (from, to)) = (*random.pick(&pairs), *random.pick(&pairs));
                let part = text[from..to].to_owned();
                if text[start..].starts_with(&part[..1]) {
                    text.replace_range(start..end, &part);
                }
            }
            7 => {
                let all = lines(&text);
                let ((start, end), (at, _)) = (*random.pick(&all), *random.pick(&all));
                let line = text[start..end].to_owned();
                text.insert_str(at, &line);
            }
            _ => {
                let (start, end) = *random.pick(&lines(&text));
                text.replace_range(start..end, "");
            }
        }
    }
    text
}

#[derive(Default)]
struct Count {
    read: usize,
    accepted: usize,
    run: usize,
}

fn run(page: &Page, files: &Files) -> bool {
    let mut mistakes = Vec::new();
    let document = output::document(page, files, &mut mistakes);
    assert_eq!(document.is_none(), mistakes.iter().any(Mistake::is_error), "{mistakes:?}");
    let Some(document) = document else { return false };
    let written = file::write(&document);
    let document = file::read(&written).unwrap_or_else(|error| panic!("{error:?}"));
    assert!(file::write(&document) == written);
    let first: Vec<_> = document.state.iter().map(|state| (state.name.clone(), state.initial.clone())).collect();
    let mut view = View::new(Arc::new(Logic::prepare(&document)), document);
    let missing: Vec<String> = view.missing().into_iter().map(str::to_owned).collect();
    for (name, value) in first.into_iter().filter(|(name, _)| missing.iter().any(|missing| **missing == **name)) {
        let slot = view.slot(&name).unwrap();
        view.give(slot, value);
    }
    view.resize(400.0, 600.0, 1.0);
    let start = Instant::now();
    for second in 0..4 {
        view.update(second as f64);
        while view.next_event().is_some() {}
    }
    assert!(start.elapsed() < LONGEST, "{:?}", start.elapsed());
    true
}

fn check_one(text: &str, component: &str, parts: &str, count: &mut Count) {
    let resolver = |_: &str, _: Option<&str>| Ok(ModuleSource { id: "parts.loom".into(), text: parts.into() });
    let options =
        Options { component: Some(component), resolver: Some(&resolver), id: Some("page.loom"), ..Options::default() };
    let mut mistakes = Vec::new();
    let files = Files::load(text, &options, &mut mistakes);
    if mistakes.iter().any(Mistake::is_error) {
        return;
    }
    count.read += 1;
    let (page, mistakes) = quick(text, || {
        let mut mistakes = mistakes.clone();
        (check(&files, Some(component), &mut mistakes), mistakes)
    });
    assert_eq!(page.is_none(), mistakes.iter().any(Mistake::is_error), "{mistakes:?}");
    for mistake in &mistakes {
        files.line_and_column(mistake.place);
        assert!(!mistake.message.is_empty());
    }
    if let Some(page) = page {
        count.accepted += 1;
        assert_eq!(valid::mistakes(&page), Vec::<String>::new());
        count.run += run(&page, &files) as usize;
    }
}

#[test]
fn a_changed_page_is_checked_without_a_crash() {
    let rounds: usize = std::env::var("LOOM_FUZZ_ITERATIONS").ok().and_then(|n| n.parse().ok()).unwrap_or(4_000);
    let seed: u64 = std::env::var("LOOM_FUZZED_SEED").ok().and_then(|n| n.parse().ok()).unwrap_or(1);
    let parts = example("parts");
    let pages: Vec<String> = PAGES.iter().map(|(name, _)| example(name)).chain([parts.clone()]).collect();
    let work = |thread: usize| {
        let mut random = Random(0x9e37_79b9_7f4a_7c15 ^ (seed * 1_000 + thread as u64 + 1));
        let mut count = Count::default();
        for _ in 0..rounds / THREADS {
            let which = random.below(PAGES.len());
            let is_in_parts = random.below(6) == 0;
            let changed = change(if is_in_parts { &parts } else { &pages[which] }, &pages, &mut random);
            let (page, parts) = if is_in_parts { (&pages[which], &changed) } else { (&changed, &parts) };
            let run = || {
                let mut one = Count::default();
                check_one(page, PAGES[which].1, parts, &mut one);
                one
            };
            match std::panic::catch_unwind(run) {
                Ok(one) => {
                    count.read += one.read;
                    count.accepted += one.accepted;
                    count.run += one.run;
                }
                Err(_) => panic!("this page fails:\n{changed}"),
            }
        }
        count
    };
    let counts: Vec<Count> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..THREADS).map(|thread| scope.spawn(move || work(thread))).collect();
        threads.into_iter().map(|thread| thread.join().unwrap()).collect()
    });
    let total = |of: fn(&Count) -> usize| counts.iter().map(of).sum::<usize>();
    let (read, accepted, run) = (total(|c| c.read), total(|c| c.accepted), total(|c| c.run));
    println!("{read} of {rounds} pages were read, {accepted} accepted, and {run} run");
    assert!(read > rounds / 4);
    assert!(accepted > rounds / 200);
    assert!(run > rounds / 1_000);
}
