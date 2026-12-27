use std::cmp::Reverse;

use loom_compiler::next::parser::parse;
use loom_compiler::next::place::Place;
use loom_compiler::next::print::print;
use loom_compiler::next::syntax::{Comment, Declaration, File, Stands};

pub struct Placed {
    pub text: String,
    pub homeless: Vec<Comment>,
    pub is_same: bool,
}

struct Pair {
    old: Place,
    new: Place,
}

struct Insertion {
    at: usize,
    text: String,
}

pub fn placed(tree: File, source: &str, comments: &[Comment], file: u32) -> Placed {
    let text = print(&tree);
    if comments.is_empty() {
        return Placed { text, homeless: Vec::new(), is_same: true };
    }
    let (new, mistakes) = parse(&text, 0);
    let ((shape, from), (new_shape, to)) = (split(&tree), split(&new));
    if !mistakes.is_empty() || shape != new_shape || from.len() != to.len() {
        let text = print(&File { comments: comments.to_vec(), ..tree });
        return Placed { text, homeless: Vec::new(), is_same: false };
    }
    let is_real = |(old, _): &(Place, Place)| !old.is_nowhere() && old.file == file && old.end > old.start;
    let pairs = from.into_iter().zip(to).filter(is_real).map(|(old, new)| Pair { old, new }).collect();
    let finder = Finder { text: &text, source, pairs, top: top(&new) };
    let mut kept: Vec<Insertion> = Vec::new();
    let mut homeless = Vec::new();
    for comment in comments {
        let found = finder.place(comment);
        if found.is_none() {
            homeless.push(comment.clone());
        }
        kept.push(found.unwrap_or_else(|| finder.at_top(comment)));
    }
    let reads = |all: &[Insertion]| {
        let (again, mistakes) = parse(&inserted(&text, all), 0);
        (mistakes.is_empty() && split(&again).0 == shape && again.comments.len() == all.len()).then_some(again)
    };
    if let Some(again) = reads(&kept) {
        return Placed { text: print(&again), homeless, is_same: true };
    }
    let mut sure: Vec<Insertion> = Vec::new();
    for (insertion, comment) in kept.into_iter().zip(comments) {
        sure.push(insertion);
        if reads(&sure).is_none() {
            sure.pop();
            sure.push(finder.at_top(comment));
            if !homeless.contains(comment) {
                homeless.push(comment.clone());
            }
        }
    }
    let again = reads(&sure);
    let is_same = again.is_some();
    Placed { text: again.map_or(text, |again| print(&again)), homeless, is_same }
}

fn top(tree: &File) -> usize {
    let last = tree.declarations.iter().rev().find(|declaration| matches!(declaration, Declaration::Component(_)));
    let place = last.or(tree.declarations.first()).map(Declaration::place);
    place.map_or(0, |place| place.start as usize)
}

fn split(tree: &File) -> (String, Vec<Place>) {
    let bare = File { comments: Vec::new(), imports: tree.imports.clone(), declarations: tree.declarations.clone() };
    let written = format!("{bare:?}");
    let mut parts = written.split('@');
    let mut shape = parts.next().unwrap_or_default().to_owned();
    let mut places = Vec::new();
    for part in parts {
        let end = part.find(|c: char| !c.is_ascii_digit() && c != ':' && c != '.').unwrap_or(part.len());
        let numbers: Vec<u32> = part[..end].split([':', '.']).filter_map(|number| number.parse().ok()).collect();
        shape += "@";
        if let [file, start, end] = numbers[..] {
            places.push(Place { file, start, end });
        } else {
            shape += &part[..end];
        }
        shape += &part[end..];
    }
    (shape, places)
}

fn inserted(text: &str, all: &[Insertion]) -> String {
    let mut order: Vec<&Insertion> = all.iter().collect();
    order.sort_by_key(|insertion| insertion.at);
    let mut out = String::new();
    let mut from = 0;
    for insertion in order {
        out += &text[from..insertion.at];
        out += &insertion.text;
        from = insertion.at;
    }
    out + &text[from..]
}

struct Finder<'a> {
    text: &'a str,
    source: &'a str,
    pairs: Vec<Pair>,
    top: usize,
}

impl Finder<'_> {
    fn place(&self, comment: &Comment) -> Option<Insertion> {
        let token = comment.beside;
        let size = |pair: &&Pair| (pair.old.end - pair.old.start, pair.new.end - pair.new.start);
        let exact = |is_it: &dyn Fn(&Pair) -> bool| self.pairs.iter().filter(|pair| is_it(pair)).max_by_key(size);
        let inside = self
            .pairs
            .iter()
            .filter(|pair| pair.old.start <= token.start && token.end <= pair.old.end)
            .min_by_key(size)
            .map(|pair| pair.old);
        let is_near = |pair: &Pair| {
            inside
                .is_none_or(|around| around.start <= pair.old.start && pair.old.end <= around.end && pair.old != around)
        };
        let next = || {
            let after = self.pairs.iter().filter(|pair| is_near(pair) && pair.old.start >= comment.place.end);
            let wide = |pair: &&Pair| (pair.old.start, Reverse(size(pair)));
            let lines = after.clone().filter(|pair| self.stands_alone(pair.new.start as usize));
            if comment.stands == Stands::After { after.min_by_key(wide) } else { lines.min_by_key(wide) }
        };
        let last = || {
            let before = self.pairs.iter().filter(|pair| is_near(pair) && pair.old.end <= comment.place.start);
            before.max_by_key(|pair| (pair.old.end, size(pair)))
        };
        match comment.stands {
            Stands::After => {
                if let Some(pair) = exact(&|pair| pair.old.end == token.end) {
                    return Some(self.after(comment, pair.new.end as usize));
                }
                let around = inside?;
                if self.source[token.start as usize..].starts_with('{')
                    && !self.opens(around.start, token.start)
                    && let Some(at) = self.opening(around)
                {
                    return Some(self.after(comment, at));
                }
                let only_closes = |pair: &&Pair| {
                    let between = &self.source[pair.old.end as usize..comment.place.start as usize];
                    between.contains('}') && between.chars().all(|c| c == '}' || c.is_whitespace())
                };
                if let Some(pair) = last().filter(only_closes) {
                    return Some(self.after(comment, pair.new.end as usize));
                }
                match (next(), last()) {
                    (Some(pair), _) => Some(self.before_gap(comment, pair.new.start as usize)),
                    (None, Some(pair)) => Some(self.after(comment, pair.new.end as usize)),
                    (None, None) => self.within(comment, around),
                }
            }
            Stands::Above | Stands::Before => {
                if let Some(pair) = exact(&|pair| pair.old.start == token.start) {
                    return Some(self.above(comment, pair.new.start as usize));
                }
                if inside.is_none() && !self.is_at_the_end(comment) {
                    return None;
                }
                if self.source[token.start as usize..].starts_with(['}', ')', ']']) {
                    let is_first = |pair: &Pair| self.opens(pair.old.end, comment.place.start);
                    return match last().filter(|pair| !is_first(pair)) {
                        Some(pair) => Some(self.below(comment, pair.new.end as usize)),
                        None => self.within(comment, inside?),
                    };
                }
                match (last(), next()) {
                    (_, Some(pair)) if inside.is_some() => Some(self.above(comment, pair.new.start as usize)),
                    (Some(pair), _) => Some(self.below(comment, pair.new.end as usize)),
                    _ => self.within(comment, inside?),
                }
            }
        }
    }

    fn stands_alone(&self, at: usize) -> bool {
        let before = self.text[..at].trim_end_matches([' ', '\n']);
        before.len() == at || self.text[before.len()..at].contains('\n') || before.ends_with('{')
    }

    fn opening(&self, around: Place) -> Option<usize> {
        let new = self.pairs.iter().find(|pair| pair.old == around)?.new;
        let (mut depth, mut is_text, mut last) = (0, false, ' ');
        for (at, c) in self.text[..new.end as usize].char_indices().skip_while(|(at, _)| *at < new.start as usize) {
            match c {
                '"' if last != '\\' => is_text = !is_text,
                _ if is_text => {}
                '(' | '[' => depth += 1,
                ')' | ']' => depth -= 1,
                '{' if depth == 0 => return Some(at + 1),
                _ => {}
            }
            last = c;
        }
        None
    }

    fn opens(&self, from: u32, to: u32) -> bool {
        self.source[from as usize..to as usize].lines().any(|line| {
            let code = line.split("//").next().unwrap_or_default();
            code.contains('{')
        })
    }

    fn is_at_the_end(&self, comment: &Comment) -> bool {
        self.pairs.iter().all(|pair| pair.old.end <= comment.place.start)
    }

    fn within(&self, comment: &Comment, around: Place) -> Option<Insertion> {
        let pair = self.pairs.iter().find(|pair| pair.old == around)?;
        let end = pair.new.end as usize;
        let is_block = self.text[..end].ends_with('}');
        Some(if is_block { self.below(comment, end - 1) } else { self.above(comment, pair.new.start as usize) })
    }

    fn at_top(&self, comment: &Comment) -> Insertion {
        Insertion { at: self.top, text: format!("{}\n", comment.text) }
    }

    fn above(&self, comment: &Comment, at: usize) -> Insertion {
        let is_before = comment.stands == Stands::Before;
        let text = if is_before { format!("{} ", comment.text) } else { format!("\n{}\n", comment.text) };
        Insertion { at, text }
    }

    fn below(&self, comment: &Comment, at: usize) -> Insertion {
        Insertion { at, text: format!("\n{}\n", comment.text) }
    }

    fn after(&self, comment: &Comment, at: usize) -> Insertion {
        let end = if comment.text.starts_with("//") { "\n" } else { "" };
        Insertion { at, text: format!(" {}{end}", comment.text) }
    }

    fn before_gap(&self, comment: &Comment, at: usize) -> Insertion {
        self.after(comment, self.text[..at].trim_end().len())
    }
}
