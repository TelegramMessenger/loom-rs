use std::cell::Cell;
use std::ops::{Range, RangeBounds};

use loom_compiler::next::parser::parse;
use loom_page::text::is_mark;

const MOST_READ: usize = 8 << 20;
const MOST_MENDED: usize = 3 << 20;
const MOST_WHOLE: usize = 1 << 18;
const PIECE: usize = 40;
const DEEPEST: usize = 500;
const NEAR: usize = 24;
const SHORT: usize = 32 << 10;
const FILLERS: [&str; 10] =
    ["", "()", " = 0", " {}", " { Text(\"\") }", ": 0", ": Text(\"\")", " => 0", " in [] { Text(\"\") }", " catch {}"];
const BODIES: [&str; 5] = [" {}", " { Text(\"\") }", " = 0", " -> int", " -> int = 0"];
const NAMES_ARGUMENTS: [&str; 2] = ["", "()"];
const HEAD: &str = "if 0";
const CONTINUING: [&str; 6] = ["else", "catch", "key", "in", "from", "case"];
const DECLARING: [&str; 10] = ["state", "let", "var", "func", "event", "slot", "for", "component", "type", "enum"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Open {
    Brace,
    Bracket,
    Round,
    Code,
    Text,
    Raw,
    Line,
    Comment,
}

impl Open {
    fn start(self) -> &'static str {
        match self {
            Open::Brace => "{",
            Open::Bracket => "[",
            Open::Round => "(",
            Open::Code => "\\(",
            Open::Text => "\"",
            Open::Raw => "\"\"\"",
            Open::Line => "//",
            Open::Comment => "/*",
        }
    }

    fn close(self) -> &'static str {
        match self {
            Open::Brace => "}",
            Open::Bracket => "]",
            Open::Round | Open::Code => ")",
            Open::Text => "\"",
            Open::Raw => "\"\"\"",
            Open::Line => "\n",
            Open::Comment => "*/",
        }
    }

    fn holds_values(self) -> bool {
        matches!(self, Open::Round | Open::Bracket | Open::Code)
    }
}

#[derive(Clone, Default)]
pub struct Scan {
    pub open: Vec<(Open, usize)>,
}

impl Scan {
    pub fn until(text: &str, end: usize) -> Scan {
        let mut scan = Scan::default();
        scan.on(text, 0..end);
        scan
    }

    fn on(&mut self, text: &str, over: Range<usize>) {
        let mut at = over.start;
        while at < over.end {
            at += self.step(text, at);
        }
    }

    pub fn inside(&self) -> Option<Open> {
        self.open.last().map(|(open, _)| *open)
    }

    pub fn is_too_deep(&self) -> bool {
        self.open.len() > DEEPEST
    }

    pub fn step(&mut self, text: &str, at: usize) -> usize {
        let rest = &text[at..];
        let inside = self.inside();
        let one = rest.chars().next().map_or(1, char::len_utf8);
        if let Some(open @ (Open::Raw | Open::Comment | Open::Line)) = inside {
            if rest.starts_with(open.close()) {
                self.open.pop();
                return open.close().len();
            }
            return one;
        }
        if inside == Some(Open::Text) {
            if rest.starts_with(Open::Code.start()) {
                self.open.push((Open::Code, at));
                return Open::Code.start().len();
            }
            if rest.starts_with(['"', '\n', '\r']) {
                self.open.pop();
            }
            let is_escape = rest.starts_with("\\\"") || rest.starts_with("\\\\");
            return if is_escape { 2 } else { one };
        }
        let starts = [Open::Raw, Open::Line, Open::Comment, Open::Text, Open::Brace, Open::Bracket, Open::Round];
        if let Some(open) = starts.into_iter().find(|open| rest.starts_with(open.start())) {
            self.open.push((open, at));
            return open.start().len();
        }
        if inside.is_some_and(|open| rest.starts_with(open.close())) {
            self.open.pop();
        }
        one
    }

    fn closed(&self, text: &str, within: impl RangeBounds<usize>) -> String {
        let close = |(open, at): &(Open, usize)| {
            let is_try = *open == Open::Brace && text[..*at].trim_end().ends_with("try");
            if is_try { "} catch {}" } else { open.close() }
        };
        self.open.iter().rev().filter(|(_, at)| within.contains(at)).map(close).collect()
    }
}

pub fn first_mistake(text: &str) -> Option<usize> {
    let (_, mistakes) = parse(text, 0);
    mistakes.iter().filter(|mistake| mistake.is_error()).map(|mistake| mistake.place.start as usize).min()
}

pub fn blank(text: &str) -> String {
    let kept = |c: char| if matches!(c, '\n' | '\r') { c.to_string() } else { " ".repeat(c.len_utf8()) };
    text.chars().map(kept).collect()
}

pub fn line_of(text: &str, at: usize) -> Range<usize> {
    let start = text[..at].rfind('\n').map_or(0, |end| end + 1);
    start..text[at..].find('\n').map_or(text.len(), |end| at + end)
}

pub fn is_part(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || is_mark(c)
}

pub fn last_word(text: &str) -> &str {
    let text = text.trim_end();
    &text[text.trim_end_matches(is_part).len()..]
}

pub fn declares(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        let is_whole = !text[..at].ends_with(is_part) && !text[at + name.len()..].starts_with(is_part);
        is_whole && DECLARING.contains(&last_word(&text[..at]))
    })
}

struct Mended {
    text: String,
    close: String,
    lost: String,
}

fn mended(text: &str, from: usize) -> Option<Mended> {
    let mut left = MOST_WHOLE;
    mended_within(text, from, &mut left).or_else(|| {
        left += MOST_MENDED - MOST_WHOLE;
        let (pieces, lost) = mended_in_pieces(text, from, &mut left);
        let whole = mended_within(&pieces, from, &mut left)?;
        Some(Mended { lost: lost + &whole.lost, ..whole })
    })
}

fn mended_in_pieces(text: &str, from: usize, left: &mut usize) -> (String, String) {
    let mut made = text.to_owned();
    let mut lost = String::new();
    let mut scan = Scan::until(text, from);
    let mut around = near_end(&text[..from], 0);
    let mut start = from;
    while start < made.len() {
        let end = end_of_piece(&made, start, scan.clone());
        let framed = format!("{around}{}", &made[start..end]);
        let it = mended_within(&framed, around.len(), left);
        if let Some(it) = &it {
            made.replace_range(start..end, &it.text[around.len()..]);
            lost += &it.lost;
        }
        scan.on(&made, start..end);
        around = near_end(it.as_ref().map_or(&framed, |it| &it.text), 0);
        start = end;
    }
    (made, lost)
}

fn end_of_piece(text: &str, start: usize, mut scan: Scan) -> usize {
    let mut at = start;
    for (i, line) in text[start..].split_inclusive('\n').enumerate() {
        if i >= PIECE && scan.inside() == Some(Open::Brace) && begins(text, at) {
            break;
        }
        let end = at + line.len();
        scan.on(text, at..end);
        at = end;
    }
    at
}

fn mended_within(text: &str, from: usize, left: &mut usize) -> Option<Mended> {
    let mut made = text.to_owned();
    let mut lost = String::new();
    let mistake = |made: &str| {
        let scan = Scan::until(made, made.len());
        let close = scan.closed(made, ..);
        let wrong = |filled: &str| first_mistake(&format!("{made}{filled}{close}")).filter(|at| *at < made.len());
        let is_still_open = |at: usize| scan.open.iter().any(|(_, open)| *open == at);
        let at = wrong("").and_then(|at| if is_still_open(at) { wrong(&format!(" {HEAD} {{}}")) } else { Some(at) });
        (at.unwrap_or(usize::MAX), close)
    };
    let (mut at, mut close) = mistake(&made);
    loop {
        if at == usize::MAX {
            return Some(Mended { text: made, close, lost });
        }
        if at < from {
            return None;
        }
        let ways = ways_to_mend(&made, from, at);
        *left = left.checked_sub(ways.len() * made.len())?;
        let ways = ways.into_iter().map(|(part, head)| {
            let mut next = made.clone();
            let nothing = blank(&made[part.clone()]);
            next.replace_range(part.clone(), &nothing);
            next.replace_range(part.start..part.start + head.len(), head);
            let (at, close) = mistake(&next);
            (at, close, next, part)
        });
        let best = ways.reduce(|best, way| if way.0 > best.0 { way } else { best })?;
        lost += &made[best.3];
        lost.push('\n');
        (at, close, made) = (best.0, best.1, best.2);
    }
}

pub fn mended_whole(text: &str) -> Option<(String, String)> {
    let Mended { text, close, lost } = mended(text, 0)?;
    let mut made = text;
    let code = made.trim_end().len();
    if !close.is_empty() {
        made.get(code..code + close.len()).filter(|space| space.len() + code < made.len())?;
        made.replace_range(code..code + close.len(), &close);
    }
    first_mistake(&made).is_none().then_some((made, lost))
}

fn ways_to_mend(text: &str, from: usize, at: usize) -> Vec<(Range<usize>, &'static str)> {
    let scan = Scan::until(text, at);
    let mut ways = Vec::new();
    let holding = scan.open.iter().rev().take_while(|(open, _)| *open != Open::Brace);
    let holding: Vec<(Open, usize)> = holding.filter(|(open, _)| open.holds_values()).copied().collect();
    for (open, start) in &holding {
        let start = start + open.start().len();
        let end = end_of(text, start).filter(|end| text[*end..].starts_with(open.close()));
        ways.extend(end.map(|end| (start..end, "")));
    }
    if text[at..].starts_with([')', ']']) {
        ways.push((at..at + 1, ""));
    }
    let first = holding.last().map_or(at, |(_, start)| *start);
    ways.extend(statement(text, first));
    let line = line_of(text, at);
    let before = text[..line.start].trim_end();
    if text[line.start..at].trim().is_empty() || !ends_one(before) {
        let last = before.char_indices().next_back().filter(|(last, _)| *last >= from);
        ways.extend(last.and_then(|(last, _)| statement(text, last)));
    }
    ways.retain(|(part, head)| {
        part.start >= from && !matches!(text[part.clone()].trim(), "" | HEAD) && head.len() <= part.len()
    });
    ways
}

fn end_of(text: &str, start: usize) -> Option<usize> {
    end_at(text, start, &[')', ']', '}'])
}

fn end_of_block(text: &str, start: usize) -> Option<usize> {
    end_at(text, start, &['}'])
}

fn end_at(text: &str, start: usize, ends: &[char]) -> Option<usize> {
    let mut scan = Scan::default();
    let mut at = start;
    while at < text.len() {
        if scan.open.is_empty() && text[at..].starts_with(ends) {
            return Some(at);
        }
        at += scan.step(text, at);
    }
    None
}

fn statement(text: &str, at: usize) -> Option<(Range<usize>, &'static str)> {
    let line = line_of(text, at);
    let scan = Scan::until(text, at);
    let brace = scan.open.iter().rfind(|(open, _)| *open == Open::Brace).map_or(0, |(_, brace)| brace + 1);
    let start = line.start.max(brace);
    let end = end_of_block(&text[..line.end], start).unwrap_or(line.end);
    let mut inside = Scan::default();
    inside.on(text, start..end);
    match inside.open.iter().find(|(open, _)| *open == Open::Brace) {
        Some((_, brace)) => Some((start..*brace, HEAD)),
        None => (end == line.end || text[end..].starts_with('}')).then_some((start..end, "")),
    }
}

fn begins(text: &str, at: usize) -> bool {
    let line = text[at..].trim_start_matches([' ', '\t']);
    let word = line.split(|c| !is_part(c)).next().unwrap_or_default();
    !word.is_empty() && !CONTINUING.contains(&word) && ends_one(text[..at].trim_end())
}

fn ends_one(text: &str) -> bool {
    text.ends_with(|c: char| is_part(c) || matches!(c, ')' | ']' | '}' | '"'))
}

fn is_switch(text: &str, brace: usize) -> bool {
    text[line_of(text, brace).start..brace].split(|c| !is_part(c)).any(|word| word == "switch")
}

pub fn is_in_switch(text: &str, scan: &Scan) -> bool {
    scan.open.last().is_some_and(|(open, at)| *open == Open::Brace && is_switch(text, *at))
}

fn near_end(text: &str, near: usize) -> String {
    let mut starts: Vec<(usize, usize)> = Vec::new();
    let mut scan = Scan::default();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if scan.inside() == Some(Open::Brace) {
            starts.push((at, scan.open.len()));
        }
        let end = at + line.len();
        while at < end {
            at += scan.step(text, at);
        }
    }
    let last = text.rmatch_indices('\n').nth(near).map_or(0, |(at, _)| at + 1);
    let mut made = String::new();
    let mut kept = 0;
    for (i, (open, brace)) in scan.open.iter().enumerate() {
        if *open != Open::Brace || is_switch(text, *brace) {
            continue;
        }
        let first = line_of(text, *brace).end.max(kept);
        let most = scan.open.get(i + 1).map_or(last, |(_, next)| line_of(text, *next).start.min(*next));
        let is_right = |(at, depth): &&(usize, usize)| *depth == i + 1 && *at <= most && begins(text, *at);
        if let Some((start, _)) = starts.iter().rev().find(is_right).filter(|(start, _)| *start > first) {
            made += &text[kept..first];
            made.push('\n');
            kept = *start;
        }
    }
    made + &text[kept..]
}

fn near_start(before: &str, tail: &str, near: usize) -> String {
    let text = format!("{before}{tail}");
    let mut scan = Scan::until(before, before.len());
    let mut at = before.len();
    for (i, line) in tail.split_inclusive('\n').enumerate() {
        if i > near && scan.inside() == Some(Open::Brace) && begins(&text, at) {
            return format!("{}{}", &text[before.len()..at], scan.closed(&text, ..));
        }
        let end = at + line.len();
        while at < end {
            at += scan.step(&text, at);
        }
    }
    tail.to_owned()
}

fn is_after_a_loop(text: &str) -> bool {
    let end = text.trim_end().len();
    let mut scan = Scan::default();
    let mut brace = None;
    let mut at = 0;
    while at < end {
        let last = scan.open.last().copied();
        let before = scan.open.len();
        at += scan.step(text, at);
        brace = last.filter(|(open, _)| at == end && *open == Open::Brace && scan.open.len() < before);
    }
    let head = brace.and_then(|(_, brace)| text[..brace].rsplit(['{', '}']).next());
    head.is_some_and(|head| head.split(|c| !is_part(c)).any(|word| word == "for"))
}

fn frame(before: &str, line: &str) -> (String, String) {
    let text = format!("{before}{line}");
    let outside = Scan::until(&text, before.len()).open;
    let scan = Scan::until(&text, text.len());
    let kept = outside.iter().zip(&scan.open).take_while(|(one, other)| one == other).count();
    let braces = |open: &[(Open, usize)]| open.iter().filter(|(open, _)| *open == Open::Brace).count();
    let opened = braces(&scan.open[kept..]);
    let frame = format!("{}{}", "}".repeat(braces(&outside[kept..])), format!(" {HEAD} {{").repeat(opened));
    (frame, "}".repeat(opened))
}

struct Rest {
    text: String,
    keeps_line: bool,
    tail: Option<usize>,
    lost: String,
}

pub struct Half {
    written: String,
    before: String,
    line: String,
    tail: String,
    tail_after_close: String,
    mended_tail: Option<(String, String)>,
    closed_tail: Option<(String, String)>,
    lost: String,
    inner: String,
    outer: String,
    held: String,
    braces: String,
    whole: String,
    ended: String,
    left: Cell<usize>,
}

pub fn repaired(text: &str, word: &Range<usize>, marker: &str) -> Option<Made> {
    Half::new(text, word).repaired(marker).or_else(|| {
        let before = &text[..line_of(text, word.start).start];
        let close = Scan::until(before, before.len()).closed(before, ..);
        first_mistake(&format!("{before}{close}"))?;
        let (last, _) = before.trim_end().char_indices().next_back()?;
        let (part, _) = statement(text, last).filter(|(_, head)| head.is_empty())?;
        let mut made = text.to_owned();
        made.replace_range(part.clone(), &blank(&text[part.clone()]));
        let repaired = Half::new(&made, word).repaired(marker)?;
        Some(Made { lost: format!("{}\n{}", repaired.lost, &text[part]), ..repaired })
    })
}

pub struct Made {
    pub text: String,
    pub keeps_line: bool,
    pub shift: isize,
    pub lost: String,
}

impl Half {
    pub fn new(text: &str, word: &Range<usize>) -> Half {
        let line = line_of(text, word.start);
        let end = line.end.max(word.end);
        let head = &text[line.start..word.start];
        let (rest, tail) = (&text[word.end..end], &text[end..]);
        let start = mended(&text[..line.start], 0);
        let (start, lost) =
            start.map_or_else(|| (text[..line.start].to_owned(), String::new()), |it| (it.text, it.lost));
        let (frame, close) = frame(&start, &text[line.start..end]);
        let mended_below = |frame: &str| {
            let framed = format!("{start}{frame}");
            [framed.clone(), format!("{framed} {HEAD} {{}}")].iter().find_map(|framed| {
                let it = mended(&format!("{framed}{tail}"), framed.len())?;
                Some((format!("{}{}", &it.text[framed.len()..], it.close), it.lost))
            })
        };
        let mended_tail = mended_below(&frame);
        let whole = format!("{start}{}", &text[line.start..]);
        let is_closed = Scan::until(&whole, whole.len()).open.is_empty();
        let closed_tail = match close.is_empty() || is_closed {
            true => mended_tail.clone(),
            false => mended_below(&format!("{frame}{close}")),
        };
        let wrong = |mended: Option<(String, String)>| mended.filter(|(mended, _)| mended != tail);
        let half = Half::of(format!("{start}{head}"), rest.to_owned(), tail.to_owned());
        let written = text[..word.start].to_owned();
        Half { written, lost, mended_tail: wrong(mended_tail), closed_tail: wrong(closed_tail), ..half }
    }

    fn of(before: String, line: String, tail: String) -> Half {
        let scan = Scan::until(&before, before.len());
        let start = line_of(&before, before.len()).start;
        let values = scan.open.iter().rev().take_while(|(open, _)| *open != Open::Brace);
        let brackets = values.last().map_or(before.len(), |(_, at)| *at);
        let head = brackets.max(start);
        let kept = format!("{before}{line}");
        let ends = Scan::until(&kept, kept.len());
        Half {
            inner: scan.closed(&before, head..),
            outer: scan.closed(&before, start..head),
            held: scan.closed(&before, brackets..),
            braces: scan.closed(&before, 0..brackets),
            whole: ends.closed(&kept, ..),
            ended: ends.closed(&kept, start..),
            left: Cell::new(MOST_READ),
            before,
            line,
            tail_after_close: tail.clone(),
            tail,
            mended_tail: None,
            closed_tail: None,
            written: String::new(),
            lost: String::new(),
        }
    }

    fn near(&self) -> Half {
        let near = self.nearer(NEAR);
        if near.before.len() + near.tail.len() > SHORT { self.nearer(0) } else { near }
    }

    fn nearer(&self, near: usize) -> Half {
        let before = near_end(&self.before, near);
        let start = &before[..line_of(&before, before.len()).start];
        let (frame, close) = frame(start, &format!("{}{}", &before[start.len()..], self.line));
        let open = |tail: &String| near_start(&format!("{start}{frame}"), tail, near);
        let closed = |tail: &String| near_start(&format!("{start}{frame}{close}"), tail, near);
        let mended_tail = self.mended_tail.as_ref().map(|(tail, _)| (open(tail), String::new()));
        let closed_tail = self.closed_tail.as_ref().map(|(tail, _)| (closed(tail), String::new()));
        let (tail, tail_after_close) = (open(&self.tail), closed(&self.tail));
        let half = Half::of(before, self.line.clone(), tail);
        Half { tail_after_close, mended_tail, closed_tail, ..half }
    }

    fn rests(&self) -> Vec<Option<Rest>> {
        let Half {
            line,
            tail,
            tail_after_close,
            mended_tail,
            closed_tail,
            inner,
            outer,
            held,
            braces,
            whole,
            ended,
            ..
        } = self;
        let closed = |end: &str, tail: &str, lost: &str| Rest {
            text: format!("{line}{end}{tail}"),
            keeps_line: true,
            tail: Some(line.len() + end.len()),
            lost: lost.to_owned(),
        };
        let kept = |tail: &str, lost: &str| closed("", tail, lost);
        let after = |body: &str, tail: &str, lost: &str| {
            let head = format!("{inner}{body}{outer}");
            Rest { tail: Some(head.len()), text: head + tail, keeps_line: false, lost: lost.to_owned() }
        };
        let end = |body: &str| {
            let text = format!("{held}{body}{braces}");
            Rest { text, keeps_line: false, tail: None, lost: tail.clone() }
        };
        let mended = mended_tail.as_ref();
        let mut all = vec![
            Some(kept(tail, "")),
            Some(closed(ended, tail_after_close, "")),
            mended.map(|(tail, lost)| kept(tail, lost)),
            closed_tail.as_ref().map(|(tail, lost)| closed(ended, tail, lost)),
            Some(Rest { lost: tail.clone(), ..kept(&format!("\n{whole}"), "") }),
        ];
        for body in [""].iter().chain(&BODIES) {
            let mended = mended.map(|(tail, lost)| after(body, tail, lost));
            all.extend([Some(after(body, tail, "")), mended, Some(end(body))]);
        }
        all
    }

    fn repaired(&self, marker: &str) -> Option<Made> {
        let text = format!("{}{marker}{}{}", self.written, self.line, self.tail);
        if first_mistake(&text).is_none() {
            return Some(Made { text, keeps_line: true, shift: 0, lost: String::new() });
        }
        let near = self.near();
        let is_short = near.before.len() + near.tail.len() < self.before.len() + self.tail.len();
        let (rests, near_rests) = (self.rests(), near.rests());
        let mut left = MOST_READ;
        for (i, (rest, near_rest)) in rests.iter().zip(&near_rests).enumerate() {
            let (Some(rest), Some(near_rest)) = (rest, near_rest) else { continue };
            let fillers: &[&str] = if i < 8 { &FILLERS } else { &NAMES_ARGUMENTS };
            for filler in fillers {
                let made = format!("{}{marker}{filler}{}", near.before, near_rest.text);
                left = left.checked_sub(made.len())?;
                if first_mistake(&made).is_some() {
                    continue;
                }
                let text = format!("{}{marker}{filler}{}", self.before, rest.text);
                left = left.checked_sub(text.len())?;
                if is_short && first_mistake(&text).is_some() {
                    continue;
                }
                let shift = rest.tail.map_or(0, |tail| (filler.len() + tail) as isize - self.line.len() as isize);
                let lost = format!("{}\n{}", self.lost, rest.lost);
                return Some(Made { text, keeps_line: rest.keeps_line && filler.is_empty(), shift, lost });
            }
        }
        None
    }

    pub fn is_in_values(&self) -> bool {
        Scan::until(&self.before, self.before.len()).inside().is_some_and(Open::holds_values)
    }

    pub fn is_after_a_loop(&self) -> bool {
        self.before.trim_end().strip_suffix('.').is_some_and(is_after_a_loop)
    }

    pub fn fits(&self) -> impl Fn(&str, &str) -> bool {
        let near = self.near();
        let mut rests: Vec<String> = near.rests().into_iter().flatten().map(|rest| rest.text).collect();
        rests.dedup();
        move |word, after| {
            rests.iter().any(|rest| {
                let text = format!("{}{word}{after}{rest}", near.before);
                let left = self.left.get().checked_sub(text.len());
                self.left.set(left.unwrap_or(0));
                left.is_some() && first_mistake(&text).is_none()
            })
        }
    }
}
