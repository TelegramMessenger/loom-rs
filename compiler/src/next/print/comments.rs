use std::ops::Range;

use super::super::place::Place;
use super::super::syntax::{Comment, File, Stands};
use super::doc::Doc;

pub struct Comments<'a> {
    all: Vec<Held<'a>>,
}

struct Held<'a> {
    at: u32,
    comment: &'a Comment,
    is_written: bool,
}

#[derive(Default)]
pub struct Around {
    pub above: Vec<Doc>,
    pub before: String,
    pub after: String,
    is_ended: bool,
}

fn at(comment: &Comment) -> u32 {
    match comment.stands {
        Stands::After => comment.beside.end.saturating_sub(1),
        Stands::Above | Stands::Before => comment.beside.start,
    }
}

impl<'a> Comments<'a> {
    pub fn new(file: &'a File, first: Option<Place>) -> Comments<'a> {
        let mut all: Vec<Held> =
            file.comments.iter().map(|comment| Held { at: at(comment), comment, is_written: false }).collect();
        let is_mark = |held: &&mut Held| held.comment.text == super::super::CONVERTED;
        if let (Some(mark), Some(first)) = (all.first_mut().filter(is_mark), first) {
            mark.at = first.start;
        }
        all.sort_by_key(|held| (held.at, held.comment.place.start));
        Comments { all }
    }

    fn within(&self, range: Range<u32>) -> Range<usize> {
        let start = self.all.partition_point(|held| held.at < range.start);
        start..start.max(self.all.partition_point(|held| held.at < range.end))
    }

    pub fn take(&mut self, range: Range<u32>, is_wanted: impl Fn(&Comment) -> bool) -> Vec<&'a Comment> {
        let range = self.within(range);
        let waiting = self.all[range].iter_mut().filter(|held| !held.is_written && is_wanted(held.comment));
        waiting
            .map(|held| {
                held.is_written = true;
                held.comment
            })
            .collect()
    }

    pub fn has(&self, range: Range<u32>, is_wanted: impl Fn(&Comment) -> bool) -> bool {
        self.all[self.within(range)].iter().any(|held| !held.is_written && is_wanted(held.comment))
    }

    pub fn around(&mut self, place: Place) -> Around {
        let mut around = Around::default();
        if self.all.is_empty() || place.is_nowhere() {
            return around;
        }
        around.lead(self.take(place.start..place.start + 1, |comment| comment.stands != Stands::After));
        around.trail(self.take(place.end - 1..place.end, |comment| comment.stands == Stands::After));
        around
    }

    pub fn between(&mut self, from: u32, to: u32) -> Around {
        let mut around = Around::default();
        let is_between = |comment: &Comment| comment.place.start >= from && comment.place.end <= to;
        for comment in self.take(from.saturating_sub(1)..to.saturating_add(1), is_between) {
            if comment.stands == Stands::After {
                around.trail(vec![comment]);
            } else {
                around.lead(vec![comment]);
            }
        }
        around
    }
}

impl Around {
    fn lead(&mut self, all: Vec<&Comment>) {
        for comment in all {
            if comment.stands == Stands::Before {
                self.before += &format!("{} ", comment.text);
            } else {
                self.above.push(Doc::Tail(comment.text.clone()));
            }
        }
    }

    pub fn trail(&mut self, all: Vec<&Comment>) {
        for comment in all {
            if self.is_ended {
                self.above.push(Doc::Tail(comment.text.clone()));
                continue;
            }
            self.after += &format!(" {}", comment.text);
            self.is_ended = comment.text.starts_with("//");
        }
    }

    pub fn lines(self) -> impl Iterator<Item = Doc> {
        self.above.into_iter().flat_map(|line| [line, Doc::Soft("")])
    }

    pub fn is_empty(&self) -> bool {
        self.above.is_empty() && self.before.is_empty() && self.after.is_empty()
    }
}
