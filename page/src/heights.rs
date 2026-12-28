use std::mem;
use std::vec::IntoIter;

use crate::items::Piece;

const LEAF: usize = 128;
const GUESS: f64 = 44.0;
const SAME: f32 = 0.01;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Sum {
    height: f64,
    measured: u64,
    rows: u64,
}

impl Sum {
    fn add(&mut self, o: Sum) {
        self.height += o.height;
        self.measured += o.measured;
        self.rows += o.rows;
    }

    fn weight(&self, estimate: f64, gap: f64) -> f64 {
        self.height + (self.rows - self.measured) as f64 * estimate + self.rows as f64 * gap
    }
}

#[derive(Default)]
struct Leaf {
    heights: Vec<f32>,
    sum: Sum,
}

impl Leaf {
    fn of(heights: Vec<f32>) -> Leaf {
        let mut leaf = Leaf { heights, sum: Sum::default() };
        leaf.resum();
        leaf
    }

    fn resum(&mut self) {
        let mut sum = Sum { rows: self.heights.len() as u64, ..Sum::default() };
        for &h in &self.heights {
            if !h.is_nan() {
                sum.height += f64::from(h);
                sum.measured += 1;
            }
        }
        self.sum = sum;
    }

    fn part(&self, n: usize) -> Sum {
        let mut sum = Sum { rows: n as u64, ..Sum::default() };
        for &h in &self.heights[..n] {
            if !h.is_nan() {
                sum.height += f64::from(h);
                sum.measured += 1;
            }
        }
        sum
    }
}

#[derive(Default)]
struct Joined {
    leaves: Vec<Leaf>,
    open: Vec<f32>,
}

impl Joined {
    fn close(&mut self) {
        if !self.open.is_empty() {
            self.leaves.push(Leaf::of(mem::take(&mut self.open)));
        }
    }

    fn push(&mut self, leaf: Leaf) {
        let len = leaf.heights.len();
        if self.open.len() + len > LEAF || self.open.is_empty() && len >= LEAF / 2 {
            self.close();
            self.leaves.push(leaf);
        } else {
            self.open.extend(leaf.heights);
        }
    }

    fn copy(&mut self, mut heights: &[f32]) {
        while !heights.is_empty() {
            let (now, later) = heights.split_at(heights.len().min(LEAF - self.open.len()));
            self.open.extend_from_slice(now);
            if self.open.len() == LEAF {
                self.close();
            }
            heights = later;
        }
    }

    fn guess(&mut self, mut rows: u64) {
        while rows > 0 {
            let now = rows.min((LEAF - self.open.len()) as u64);
            self.open.resize(self.open.len() + now as usize, f32::NAN);
            if self.open.len() == LEAF {
                self.close();
            }
            rows -= now;
        }
    }
}

struct Reading {
    leaves: IntoIter<Leaf>,
    leaf: Leaf,
    at: usize,
    row: u64,
}

impl Reading {
    fn go_to(&mut self, row: u64, mut into: Option<&mut Joined>) {
        while self.row < row {
            if self.at == self.leaf.heights.len() {
                let Some(leaf) = self.leaves.next() else { return };
                (self.leaf, self.at) = (leaf, 0);
            }
            let len = self.leaf.heights.len();
            let end = len.min(self.at + usize::try_from(row - self.row).unwrap_or(len));
            self.row += (end - self.at) as u64;
            match &mut into {
                Some(into) if (self.at, end) == (0, len) => {
                    into.push(mem::take(&mut self.leaf));
                    continue;
                }
                Some(into) => into.copy(&self.leaf.heights[self.at..end]),
                None => {}
            }
            self.at = end;
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Hint(Option<(u64, usize, usize)>);

#[derive(Default)]
pub struct Heights {
    leaves: Vec<Leaf>,
    tree: Vec<Sum>,
    total: Sum,
}

impl Heights {
    pub fn new(len: u64) -> Heights {
        let mut heights = Heights::default();
        heights.insert(0, len);
        heights
    }

    pub fn len(&self) -> u64 {
        self.total.rows
    }

    pub fn is_empty(&self) -> bool {
        self.total.rows == 0
    }

    pub fn estimate(&self) -> f64 {
        if self.total.measured == 0 { GUESS } else { self.total.height / self.total.measured as f64 }
    }

    pub fn height(&self, row: u64) -> Option<f64> {
        let (leaf, at) = self.locate(row)?;
        let h = self.leaves[leaf].heights[at];
        (!h.is_nan()).then_some(f64::from(h))
    }

    #[cfg(test)]
    pub fn set(&mut self, row: u64, height: f64) -> bool {
        let Some((leaf, at)) = self.locate(row) else { return false };
        self.write(leaf, at, height)
    }

    pub fn set_from(&mut self, hint: &mut Hint, row: u64, height: f64) -> bool {
        let found = match hint.0 {
            Some((last, leaf, at)) if last + 1 == row => {
                if at + 1 < self.leaves[leaf].heights.len() {
                    Some((leaf, at + 1))
                } else if leaf + 1 < self.leaves.len() {
                    Some((leaf + 1, 0))
                } else {
                    None
                }
            }
            Some((last, leaf, at)) if last == row => Some((leaf, at)),
            _ => self.locate(row),
        };
        let Some((leaf, at)) = found else {
            hint.0 = None;
            return false;
        };
        hint.0 = Some((row, leaf, at));
        self.write(leaf, at, height)
    }

    fn write(&mut self, leaf: usize, at: usize, height: f64) -> bool {
        let new = height.max(0.0) as f32;
        let old = self.leaves[leaf].heights[at];
        if (old - new).abs() <= SAME.max(2.0 * f32::EPSILON * new) {
            return false;
        }
        let mut delta = Sum { height: f64::from(new), measured: 1, rows: 0 };
        if !old.is_nan() {
            delta.height -= f64::from(old);
            delta.measured = 0;
        }
        self.leaves[leaf].heights[at] = new;
        self.leaves[leaf].sum.add(delta);
        self.total.add(delta);
        let mut k = leaf + 1;
        while k <= self.tree.len() {
            self.tree[k - 1].add(delta);
            k += k & k.wrapping_neg();
        }
        true
    }

    pub fn offset(&self, row: u64, gap: f64) -> f64 {
        self.offset_by(self.estimate(), row, gap)
    }

    pub fn offset_by(&self, estimate: f64, row: u64, gap: f64) -> f64 {
        let row = row.min(self.len());
        if row == 0 {
            return 0.0;
        }
        if row == self.len() {
            return self.total.weight(estimate, gap);
        }
        let (leaf, at) = self.locate(row).unwrap_or_default();
        let mut sum = self.before(leaf);
        sum.add(self.leaves[leaf].part(at));
        sum.weight(estimate, gap)
    }

    pub fn row_at(&self, y: f64, gap: f64) -> u64 {
        self.row_at_by(self.estimate(), y, gap)
    }

    pub fn row_at_by(&self, estimate: f64, y: f64, gap: f64) -> u64 {
        if self.is_empty() || y.is_nan() || y <= 0.0 {
            return 0;
        }
        let mut at = 0;
        let mut left = y;
        let mut step = self.tree.len().next_power_of_two();
        while step > 0 {
            let next = at + step;
            if next <= self.tree.len() {
                let w = self.tree[next - 1].weight(estimate, gap);
                if w <= left {
                    at = next;
                    left -= w;
                }
            }
            step >>= 1;
        }
        if at >= self.leaves.len() {
            return self.len() - 1;
        }
        let mut row = self.before(at).rows;
        for &h in &self.leaves[at].heights {
            let w = if h.is_nan() { estimate } else { f64::from(h) } + gap;
            if w > left {
                return row;
            }
            left -= w;
            row += 1;
        }
        (row).min(self.len() - 1)
    }

    pub fn insert(&mut self, row: u64, count: u64) {
        if count == 0 {
            return;
        }
        let row = row.min(self.len());
        let (leaf, at) = match self.locate(row) {
            Some(found) => found,
            None => match self.leaves.len() {
                0 => {
                    self.leaves.push(Leaf::default());
                    (0, 0)
                }
                n => (n - 1, self.leaves[n - 1].heights.len()),
            },
        };
        let old = &mut self.leaves[leaf];
        let tail_h = old.heights.split_off(at);
        let mut fresh = Vec::new();
        let mut left = count;
        let mut room = LEAF.saturating_sub(old.heights.len()) as u64;
        let first = left.min(room);
        old.heights.resize(old.heights.len() + first as usize, f32::NAN);
        left -= first;
        while left > 0 {
            room = (LEAF as u64).min(left);
            fresh.push(Leaf::of(vec![f32::NAN; room as usize]));
            left -= room;
        }
        let last = fresh.last_mut().unwrap_or(&mut self.leaves[leaf]);
        last.heights.extend(tail_h);
        self.leaves[leaf].resum();
        for f in &mut fresh {
            f.resum();
        }
        let n = fresh.len();
        self.leaves.splice(leaf + 1..leaf + 1, fresh);
        for k in leaf..=leaf + n {
            if self.leaves[k].heights.len() > LEAF {
                let half = self.leaves[k].heights.len() / 2;
                let h = self.leaves[k].heights.split_off(half);
                self.leaves[k].resum();
                self.leaves.insert(k + 1, Leaf::of(h));
                break;
            }
        }
        self.rebuild();
    }

    pub fn remove(&mut self, row: u64, count: u64) {
        let row = row.min(self.len());
        let mut left = count.min(self.len() - row);
        if left == 0 {
            return;
        }
        let Some((mut leaf, mut at)) = self.locate(row) else { return };
        while left > 0 {
            let l = &mut self.leaves[leaf];
            let take = (left as usize).min(l.heights.len() - at);
            l.heights.drain(at..at + take);
            l.resum();
            left -= take as u64;
            leaf += 1;
            at = 0;
        }
        self.leaves.retain(|l| !l.heights.is_empty());
        if self.leaves.len() > 2 * (self.len() as usize).div_ceil(LEAF) + 8 {
            self.repack();
        }
        self.rebuild();
    }

    pub fn edit(&mut self, pieces: &[Piece]) {
        let leaves = mem::take(&mut self.leaves).into_iter();
        let mut old = Reading { leaves, leaf: Leaf::default(), at: 0, row: 0 };
        let mut new = Joined::default();
        for &(is_kept, first, len) in pieces {
            if is_kept {
                old.go_to(first, None);
                old.go_to(first + len, Some(&mut new));
            } else {
                new.guess(len);
            }
        }
        new.close();
        self.leaves = new.leaves;
        self.rebuild();
    }

    pub fn shift(&mut self, from: u64, to: u64) {
        let (Some((a, i)), Some((b, j))) = (self.locate(from), self.locate(to)) else { return };
        if from == to {
            return;
        }
        if a == b {
            let h = &mut self.leaves[a].heights;
            if i < j {
                h[i..=j].rotate_left(1);
            } else {
                h[j..=i].rotate_right(1);
            }
            return;
        }
        let (lo, hi) = (a.min(b), a.max(b));
        let old: Vec<Sum> = self.leaves[lo..=hi].iter().map(|l| l.sum).collect();
        let carry = self.leaves[a].heights.remove(i);
        if a < b {
            for k in a + 1..b {
                let first = self.leaves[k].heights.remove(0);
                self.leaves[k - 1].heights.push(first);
            }
            let first = self.leaves[b].heights.remove(0);
            self.leaves[b - 1].heights.push(first);
            self.leaves[b].heights.insert(j, carry);
        } else {
            for k in (b + 1..a).rev() {
                let last = self.leaves[k].heights.pop().unwrap_or(f32::NAN);
                self.leaves[k + 1].heights.insert(0, last);
            }
            let last = self.leaves[b].heights.pop().unwrap_or(f32::NAN);
            self.leaves[b + 1].heights.insert(0, last);
            self.leaves[b].heights.insert(j, carry);
        }
        for (k, was) in (lo..=hi).zip(old) {
            self.leaves[k].resum();
            let now = self.leaves[k].sum;
            self.adjust(k, was, now);
        }
    }

    fn adjust(&mut self, leaf: usize, was: Sum, now: Sum) {
        let change = |s: &mut Sum| {
            s.height += now.height - was.height;
            s.measured = s.measured + now.measured - was.measured;
        };
        change(&mut self.total);
        let mut k = leaf + 1;
        while k <= self.tree.len() {
            change(&mut self.tree[k - 1]);
            k += k & k.wrapping_neg();
        }
    }

    fn repack(&mut self) {
        let mut heights = Vec::with_capacity(self.len() as usize);
        for l in self.leaves.drain(..) {
            heights.extend(l.heights);
        }
        while !heights.is_empty() {
            let rest = heights.split_off(heights.len().min(LEAF));
            self.leaves.push(Leaf::of(heights));
            heights = rest;
        }
    }

    fn rebuild(&mut self) {
        let n = self.leaves.len();
        self.tree.clear();
        self.tree.extend(self.leaves.iter().map(|l| l.sum));
        for k in 1..=n {
            let parent = k + (k & k.wrapping_neg());
            if parent <= n {
                let s = self.tree[k - 1];
                self.tree[parent - 1].add(s);
            }
        }
        let mut total = Sum::default();
        for l in &self.leaves {
            total.add(l.sum);
        }
        self.total = total;
    }

    fn before(&self, leaf: usize) -> Sum {
        let mut sum = Sum::default();
        let mut k = leaf;
        while k > 0 {
            sum.add(self.tree[k - 1]);
            k -= k & k.wrapping_neg();
        }
        sum
    }

    fn locate(&self, row: u64) -> Option<(usize, usize)> {
        if row >= self.len() {
            return None;
        }
        let mut at = 0;
        let mut left = row;
        let mut step = self.tree.len().next_power_of_two();
        while step > 0 {
            let next = at + step;
            if next <= self.tree.len() && self.tree[next - 1].rows <= left {
                at = next;
                left -= self.tree[next - 1].rows;
            }
            step >>= 1;
        }
        Some((at, left as usize))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::edited;

    struct Model {
        heights: Vec<Option<f64>>,
    }

    impl Model {
        fn estimate(&self) -> f64 {
            let known: Vec<f64> = self.heights.iter().flatten().copied().collect();
            if known.is_empty() { GUESS } else { known.iter().sum::<f64>() / known.len() as f64 }
        }

        fn offset(&self, row: usize, gap: f64) -> f64 {
            let e = self.estimate();
            self.heights[..row].iter().map(|h| h.unwrap_or(e) + gap).sum()
        }
    }

    fn next(seed: &mut u64) -> u64 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        *seed
    }

    #[test]
    fn unmeasured_rows_take_the_average() {
        let mut h = Heights::new(10);
        assert_eq!(h.offset(10, 0.0), 440.0);
        h.set(0, 20.0);
        h.set(1, 40.0);
        assert_eq!(h.estimate(), 30.0);
        assert_eq!(h.offset(3, 0.0), 90.0);
        assert_eq!(h.offset(3, 2.0), 96.0);
        assert_eq!(h.offset(10, 2.0), 320.0);
        assert_eq!(h.row_at(59.0, 0.0), 1);
        assert_eq!(h.row_at(60.0, 0.0), 2);
        assert_eq!(h.row_at(1e9, 0.0), 9);
        assert_eq!(h.height(1), Some(40.0));
        assert_eq!(h.height(2), None);
    }

    #[test]
    fn edits_keep_what_they_skip() {
        let mut h = Heights::new(300);
        h.set(0, 10.0);
        h.set(299, 30.0);
        h.insert(1, 500);
        assert_eq!(h.len(), 800);
        assert_eq!(h.height(799), Some(30.0));
        h.remove(0, 799);
        assert_eq!(h.len(), 1);
        assert_eq!(h.height(0), Some(30.0));
        h.remove(0, 1);
        assert!(h.is_empty());
        assert_eq!(h.offset(0, 0.0), 0.0);
        h.insert(5, 2);
        assert_eq!(h.len(), 2);
    }

    #[test]
    fn heights_match_a_plain_list() {
        let mut seed = 0x2545_f491_4f6c_dd1d;
        let mut h = Heights::new(0);
        let mut m = Model { heights: Vec::new() };
        for step in 0..5000 {
            let len = m.heights.len() as u64;
            match next(&mut seed) % 8 {
                7 => {
                    let mut changes = Vec::new();
                    for _ in 0..next(&mut seed) % 60 {
                        let len = m.heights.len() as u64;
                        let first = next(&mut seed) % (len + 1);
                        let removed = (next(&mut seed) % 5).min(len - first);
                        let added = next(&mut seed) % if step % 40 == 0 { 300 } else { 5 };
                        changes.push((first, removed, added));
                        let range = first as usize..(first + removed) as usize;
                        m.heights.splice(range, (0..added).map(|_| None));
                    }
                    h.edit(&edited(len, &changes));
                    assert!(h.leaves.len() <= 2 * m.heights.len().div_ceil(LEAF) + 8);
                    for (row, height) in (0..).zip(&m.heights) {
                        assert_eq!(h.height(row), *height, "row {row} after {changes:?}");
                    }
                }
                6 if len > 0 => {
                    let (from, to) = (next(&mut seed) % len, next(&mut seed) % len);
                    let to = if step % 3 == 0 { to } else { (from + to % 300).min(len - 1) };
                    h.shift(from, to);
                    let v = m.heights.remove(from as usize);
                    m.heights.insert(to as usize, v);
                    for row in [from, to] {
                        assert_eq!(h.height(row), m.heights[row as usize], "row {row} after {from} to {to}");
                    }
                }
                0 => {
                    let at = next(&mut seed) % (len + 1);
                    let n = next(&mut seed) % if step % 50 == 0 { 700 } else { 5 };
                    h.insert(at, n);
                    m.heights.splice(at as usize..at as usize, (0..n).map(|_| None));
                }
                1 if len > 0 => {
                    let at = next(&mut seed) % len;
                    let n = next(&mut seed) % 40;
                    h.remove(at, n);
                    let end = (at + n).min(len) as usize;
                    m.heights.drain(at as usize..end);
                }
                2 if len > 0 => {
                    let mut hint = Hint::default();
                    let first = next(&mut seed) % len;
                    for row in first..(first + next(&mut seed) % 300).min(len) {
                        let v = (next(&mut seed) % 200) as f64 / 4.0;
                        h.set_from(&mut hint, row, v);
                        h.set_from(&mut hint, row, v);
                        m.heights[row as usize] = Some(v);
                    }
                    let skip = next(&mut seed) % len;
                    h.set_from(&mut hint, skip, 7.0);
                    m.heights[skip as usize] = Some(7.0);
                }
                _ if len > 0 => {
                    let at = next(&mut seed) % len;
                    let v = (next(&mut seed) % 200) as f64 / 4.0;
                    h.set(at, v);
                    m.heights[at as usize] = Some(v);
                }
                _ => {}
            }
            assert_eq!(h.len(), m.heights.len() as u64);
            let len = m.heights.len();
            if len == 0 {
                continue;
            }
            let gap = (step % 3) as f64;
            let row = next(&mut seed) as usize % (len + 1);
            let (a, b) = (h.offset(row as u64, gap), m.offset(row, gap));
            assert!((a - b).abs() < 1e-6 * b.max(1.0), "offset of {row}: {a} and {b}");
            let probe = next(&mut seed) as usize % len;
            let size = m.heights[probe].unwrap_or(m.estimate()) + gap;
            if size > 0.0 {
                let y = m.offset(probe, gap) + size.min(0.4) / 2.0;
                assert_eq!(h.row_at(y, gap), probe as u64, "row at {y}");
            }
        }
    }
}
