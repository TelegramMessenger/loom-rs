use loom_compiler::next::mistake::Mistake;
use loom_compiler::next::parser::{MOST_MISTAKES, parse};
use loom_compiler::next::print::print;
use loom_compiler::next::syntax::{Declaration, File};

use crate::comments::texts;
use crate::pages;
use crate::quick::quick;

const THREADS: usize = 4;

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

const PIECES: [&str; 92] = [
    "'",
    "&",
    "enum A { a }\n",
    "\ncomponent A(a: int)\n",
    "\nfunc b() {\n",
    "\non start() { ",
    "// note\n",
    "/* note */",
    "/* a\nnote */",
    "// note\r\n",
    "(",
    ")",
    "[",
    "]",
    "{",
    "}",
    ",",
    ":",
    ";",
    ".",
    "?.",
    "?",
    "??",
    "=>",
    "->",
    "=",
    "+=",
    "-",
    "+",
    "*",
    "/",
    "%",
    "!",
    "<",
    ">",
    "==",
    "&&",
    "||",
    "$",
    "...",
    "\"",
    "\"\"\"",
    "\\(",
    "\\",
    "//",
    "/*",
    "*/",
    "\n",
    "\r\n",
    " ",
    "#",
    "#fff",
    "0",
    "1.5",
    "50%",
    "2px",
    "9223372036854775808",
    "nil",
    "if",
    "else",
    "for",
    "in",
    "switch",
    "case",
    "let",
    "var",
    "return",
    "await",
    "try",
    "catch",
    "emit",
    "func",
    "after(1) {",
    "withAnimation(a) {",
    "key",
    "slot",
    "content",
    "state",
    "once(a)",
    "public",
    "latest",
    "exclusive",
    "a: {",
    ".onTap {",
    ".onMove { e =>",
    "if let a",
    "&& let a = b",
    "a ?? b",
    "on",
    "extern",
    "é",
    "\u{301}",
];

fn spans(text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = 0;
    let mut kind = 0;
    for (at, c) in text.char_indices() {
        let now = if c.is_alphanumeric() || c == '_' { 1 } else { 0 };
        if at > start && (now == 0 || now != kind) {
            spans.push((start, at));
            start = at;
        }
        kind = now;
    }
    spans.push((start, text.len()));
    spans
}

fn change(text: &str, random: &mut Random) -> String {
    let mut text = text.to_owned();
    for _ in 0..1 + random.below(4) {
        let spans = spans(&text);
        let (start, end) = *random.pick(&spans);
        let (other, other_end) = *random.pick(&spans);
        match random.below(8) {
            0 => text.replace_range(start..end, ""),
            1 => text.insert_str(start, random.pick(&PIECES)),
            2 => text.replace_range(start..end, random.pick(&PIECES)),
            3 | 4 => {
                let piece = text[other..other_end].to_owned();
                text.replace_range(start..end, &piece);
            }
            5 => {
                let piece: String = text[start.min(other)..start.max(other)].chars().take(400).collect();
                text.insert_str(other, &piece);
            }
            6 => text.replace_range(start.min(other)..start.max(other), ""),
            _ => text.insert_str(start, &random.pick(&PIECES).repeat(1 + random.below(300))),
        }
    }
    text
}

fn without_comments(file: &File) -> String {
    pages::without_places(&File { comments: Vec::new(), ..file.clone() })
}

fn has_last(file: &File) -> bool {
    let is_last = |declaration: &Declaration| matches!(declaration, Declaration::Component(c) if c.name.text == "Last");
    file.declarations.iter().any(is_last)
}

fn goes_on_after(source: &str, mistakes: &[Mistake]) {
    assert!(mistakes.len() <= MOST_MISTAKES && mistakes.is_sorted_by_key(|mistake| mistake.place.start));
    let is_cut_off = mistakes.iter().any(|mistake| {
        let is_within_a_line = mistake.message.starts_with("`\"` ");
        mistake.message.contains(" is missing at the end of ") && !is_within_a_line
            || mistake.message == "Texts are nested too deep here"
            || mistake.place.end as usize >= source.trim_end().len()
    });
    let may_have_stopped = mistakes.len() >= MOST_MISTAKES / 2;
    if is_cut_off || may_have_stopped {
        return;
    }
    let (file, all) = parse(&format!("{source}\ncomponent Last {{ }}\n"), 0);
    assert!(has_last(&file), "the last component is lost: {all:?}\n{source}");
}

fn rounds() -> usize {
    let wanted = std::env::var("LOOM_FUZZ_ITERATIONS").ok().and_then(|n| n.parse().ok());
    wanted.unwrap_or(if cfg!(debug_assertions) { 4_000 } else { 40_000 })
}

fn run(rounds: usize, seed: u64) -> usize {
    let pages = pages::all();
    let mut random = Random(seed);
    let mut right = 0;
    for round in 0..rounds {
        let source = change(&random.pick(&pages).1, &mut random);
        let (file, mistakes) = quick(format_args!("round {round} of {seed:x}:\n{source}"), || parse(&source, 0));
        let is_within = |place: loom_compiler::next::place::Place| {
            place.start <= place.end && source.get(place.start as usize..place.end as usize).is_some()
        };
        assert!(mistakes.iter().all(|mistake| is_within(mistake.place)), "round {round} of {seed:x}: {mistakes:?}");
        goes_on_after(&source, &mistakes);
        if !mistakes.is_empty() {
            continue;
        }
        right += 1;
        let written = print(&file);
        let (again, mistakes) = parse(&written, 0);
        let is_same = mistakes.is_empty() && without_comments(&file) == without_comments(&again);
        let told = pages::told(&written, &mistakes);
        assert!(is_same, "round {round} of {seed:x} changed when written: {told}\n{source}\n--- is\n{written}");
        assert!(
            texts(&file) == texts(&again),
            "round {round} of {seed:x} lost a comment:\n{source}\n--- is\n{written}"
        );
        let settled = print(&again);
        let is_settled = settled == written || print(&parse(&settled, 0).0) == settled;
        assert!(is_settled, "round {round} of {seed:x} is written in two ways:\n{source}\n--- is\n{written}");
    }
    right
}

#[test]
fn changed_pages_neither_crash_nor_hang_the_parser() {
    let rounds = rounds();
    let threads: Vec<_> = (1..=THREADS as u64)
        .map(|n| {
            let seed = n.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            std::thread::Builder::new().stack_size(4 << 20).spawn(move || run(rounds / THREADS, seed)).unwrap()
        })
        .collect();
    let right: usize = threads.into_iter().map(|thread| thread.join().unwrap()).sum();
    println!("{rounds} rounds, {right} of them right");
    assert!(right > rounds / 50, "only {right} of {rounds} changed pages could be read");
}

#[test]
fn a_large_file_takes_no_longer_than_its_size() {
    let hostile = [
        "(",
        "[",
        "{",
        "a.",
        "a(",
        "a[",
        "f($",
        "f($a[",
        "f($a[f(",
        "; /**/",
        ", // a\n",
        "a // a\n",
        "// a\n",
        "/* a */ ",
        "!",
        "-",
        "\"\\(",
        "x => ",
        "(a, ",
        "a ? ",
        "after(",
        "after(1) {",
        "if a {",
        "/*",
        "\"",
        "#",
        "\\",
        "1",
        "1 + ",
        ";",
        "\n",
        "a\n",
        "{ (a, ",
        "case .a: ",
        "[a: ",
        "é",
        "VStack { ",
        ".a { ",
        "component A {\n",
        "B(a b)\n",
        "B(\"a)\n",
        "f(\n",
        "a b(\n",
        "a.b(\n",
        "a ?.b(\n",
        "B()\n.a(\n",
        "#\n",
        "}\n",
        "'a'\n",
        "\"\\(a\"\n",
        "''",
        "' ",
        "'a' ",
        "a'a",
        "a(b c\n",
        "A(b c\n",
        "func a() {\n",
        "on start() {\n",
        "component A(\n",
        "B {\n",
    ];
    let size = if cfg!(debug_assertions) { 1 << 15 } else { 1 << 18 };
    std::thread::scope(|scope| {
        for pieces in hostile.chunks(hostile.len().div_ceil(THREADS)) {
            scope.spawn(move || pieces.iter().for_each(|piece| takes_no_longer(piece, size)));
        }
    });
}

fn takes_no_longer(piece: &str, size: usize) {
    for start in ["let a = ", "component A { ", "func a() {\n", "extern library a {\n", ""] {
        for end in ["", "/*", "}\n}\n"] {
            let source = format!("{start}{}{end}", piece.repeat(size / piece.len()));
            quick(format_args!("{start:?}, many {piece:?} and {end:?}"), || parse(&source, 0));
        }
    }
}
