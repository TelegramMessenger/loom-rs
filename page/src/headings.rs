use std::mem;

use crate::items::edited;
use crate::value::Value;

const ALL_ROWS: u64 = 1 << 62;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Heading {
    pub index: u64,
    pub before: bool,
    pub after: bool,
}

#[derive(Default)]
pub(crate) struct Views {
    has_heading: bool,
    before: bool,
    after: bool,
}

impl Views {
    pub(crate) fn add(&mut self, is_heading: bool) {
        if is_heading {
            (self.has_heading, self.after) = (true, false);
        } else if self.has_heading {
            self.after = true;
        } else {
            self.before = true;
        }
    }

    pub(crate) fn heading(&self, index: u64) -> Option<Heading> {
        self.has_heading.then_some(Heading { index, before: self.before, after: self.after })
    }
}

#[derive(Debug, Default)]
pub(crate) struct Headings {
    pub(crate) at: u32,
    pub(crate) id: u64,
    pub(crate) list: u64,
    pub(crate) reads: u64,
    numbered: bool,
    pub(crate) is_used: bool,
    pub(crate) outer: Vec<Value>,
    known: Vec<(u64, u64)>,
    found: Vec<Heading>,
}

fn join(ranges: &mut Vec<(u64, u64)>, (from, to): (u64, u64)) {
    match ranges.last_mut() {
        _ if from >= to => {}
        Some(last) if last.1 >= from => last.1 = last.1.max(to),
        _ => ranges.push((from, to)),
    }
}

impl Headings {
    pub(crate) fn of(at: u32, id: u64, list: u64, reads: u64, numbered: bool) -> Headings {
        Headings { at, id, list, reads, numbered, ..Headings::default() }
    }

    pub(crate) fn behind(&self, index: u64) -> Result<(u64, Option<Heading>), u64> {
        let k = self.known.partition_point(|r| r.0 < index);
        let range = k.checked_sub(1).map_or((0, 0), |k| self.known[k]);
        if range.1 < index {
            return Err(range.1);
        }
        let k = self.found.partition_point(|h| h.index < index);
        let heading = k.checked_sub(1).map(|k| self.found[k]);
        Ok((range.0, heading.filter(|h| h.index >= range.0)))
    }

    pub(crate) fn ahead(&self, index: u64) -> Result<(u64, Option<Heading>), u64> {
        let k = self.known.partition_point(|r| r.1 <= index);
        let range = self.known.get(k).copied().unwrap_or((u64::MAX, u64::MAX));
        if range.0 > index {
            return Err(range.0);
        }
        let heading = self.found.get(self.found.partition_point(|h| h.index < index)).copied();
        Ok((range.1, heading.filter(|h| h.index < range.1)))
    }

    pub(crate) fn note(&mut self, from: u64, to: u64, found: &[Heading]) {
        let k = self.found.partition_point(|h| h.index < from);
        self.found.splice(k..k, found.iter().copied());
        let k = self.known.partition_point(|r| r.1 < from);
        let mut range = (from, to);
        let mut end = k;
        while let Some(next) = self.known.get(end).filter(|r| r.0 <= range.1) {
            range = (range.0.min(next.0), range.1.max(next.1));
            end += 1;
        }
        self.known.splice(k..end, [range]);
    }

    pub(crate) fn forget(&mut self) {
        self.known.clear();
        self.found.clear();
    }

    pub(crate) fn edit(&mut self, changes: &[(u64, u64, u64)]) {
        if self.numbered {
            self.forget();
        }
        if self.known.is_empty() {
            return;
        }
        let known = mem::take(&mut self.known);
        let found = mem::take(&mut self.found);
        let (mut ranges, mut headings) = (known.into_iter().peekable(), found.into_iter().peekable());
        let mut place = 0;
        for (is_kept, first, len) in edited(ALL_ROWS, changes) {
            let end = first + len;
            let moved = |row: u64| row.max(first) - first + place;
            while let Some(&(from, to)) = ranges.peek().filter(|range| is_kept && range.0 < end) {
                join(&mut self.known, (moved(from), moved(to.min(end))));
                if to > end {
                    break;
                }
                ranges.next();
            }
            while let Some(heading) = headings.next_if(|heading| is_kept && heading.index < end) {
                if heading.index >= first {
                    self.found.push(Heading { index: moved(heading.index), ..heading });
                }
            }
            place += len;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heading(index: u64) -> Heading {
        Heading { index, before: false, after: false }
    }

    fn known(ranges: &[(u64, u64)], found: &[u64]) -> Headings {
        Headings { known: ranges.to_vec(), found: found.iter().map(|&i| heading(i)).collect(), ..Headings::default() }
    }

    fn state(headings: &Headings) -> (Vec<(u64, u64)>, Vec<u64>) {
        (headings.known.clone(), headings.found.iter().map(|h| h.index).collect())
    }

    #[test]
    fn changes_at_once_do_what_they_do_one_after_the_other() {
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut below = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        for _ in 0..2000 {
            let mut one = Headings::default();
            let mut from = below(5);
            for _ in 0..below(6) {
                let to = from + 1 + below(12);
                let found: Vec<Heading> = (from..to).filter(|_| below(4) == 0).map(heading).collect();
                one.note(from, to, &found);
                from = to + below(9);
            }
            let mut all = known(&one.known, &state(&one).1);
            let changes: Vec<_> = (0..below(12)).map(|_| (below(70), below(6), below(6))).collect();
            changes.iter().for_each(|&change| one.edit(&[change]));
            all.edit(&changes);
            assert_eq!(state(&all), state(&one), "{changes:?}");
        }
    }

    #[test]
    fn what_is_known_is_found_from_both_sides() {
        let headings = known(&[(10, 20), (30, 40)], &[12, 15, 35]);
        assert_eq!(headings.behind(20), Ok((10, Some(heading(15)))));
        assert_eq!(headings.behind(15), Ok((10, Some(heading(12)))));
        assert_eq!(headings.behind(12), Ok((10, None)));
        assert_eq!(headings.behind(35), Ok((30, None)));
        assert_eq!((headings.behind(10), headings.behind(25), headings.behind(50)), (Err(0), Err(20), Err(40)));
        assert_eq!(headings.ahead(10), Ok((20, Some(heading(12)))));
        assert_eq!(headings.ahead(12), Ok((20, Some(heading(12)))));
        assert_eq!(headings.ahead(16), Ok((20, None)));
        assert_eq!((headings.ahead(5), headings.ahead(20), headings.ahead(40)), (Err(10), Err(30), Err(u64::MAX)));
    }

    #[test]
    fn ranges_that_touch_become_one() {
        let mut headings = known(&[(10, 20), (30, 40)], &[12, 35]);
        headings.note(20, 30, &[heading(25)]);
        assert_eq!(state(&headings), (vec![(10, 40)], vec![12, 25, 35]));
        headings.note(50, 60, &[]);
        headings.note(0, 5, &[heading(1)]);
        assert_eq!(state(&headings), (vec![(0, 5), (10, 40), (50, 60)], vec![1, 12, 25, 35]));
    }

    #[test]
    fn an_edit_moves_what_is_known_and_forgets_what_it_changed() {
        let edited = |changes: &[(u64, u64, u64)]| {
            let mut headings = known(&[(10, 20), (30, 40)], &[12, 15, 35]);
            headings.edit(changes);
            state(&headings)
        };
        assert_eq!(edited(&[(0, 0, 5)]), (vec![(15, 25), (35, 45)], vec![17, 20, 40]));
        assert_eq!(edited(&[(15, 1, 0)]), (vec![(10, 19), (29, 39)], vec![12, 34]));
        assert_eq!(edited(&[(15, 1, 1)]), (vec![(10, 15), (16, 20), (30, 40)], vec![12, 35]));
        assert_eq!(edited(&[(15, 0, 3)]), (vec![(10, 15), (18, 23), (33, 43)], vec![12, 18, 38]));
        assert_eq!(edited(&[(5, 30, 0)]), (vec![(5, 10)], vec![5]));
        assert_eq!(edited(&[(20, 10, 0)]), (vec![(10, 30)], vec![12, 15, 25]));
        assert_eq!(edited(&[(50, 5, 1)]), (vec![(10, 20), (30, 40)], vec![12, 15, 35]));
        assert_eq!(edited(&[(12, 1, 0), (14, 0, 1)]), (vec![(10, 14), (15, 20), (30, 40)], vec![15, 35]));
    }
}
