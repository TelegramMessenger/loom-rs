use std::mem;

use super::containers::pick;
use super::shape::{Baseline, Justify, Side, down};
use super::{Answer, Env, INF, Layout, NONE, Size, Task};
use crate::NodeKind;

fn offset(scale: f64, side: Side, free: f64) -> f64 {
    if !free.is_finite() || free <= 0.0 {
        return 0.0;
    }
    match side {
        Side::Start | Side::Stretch => 0.0,
        Side::Center => down(free / 2.0, scale),
        Side::End => free,
    }
}

impl Layout {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn stack(
        &mut self,
        env: &mut Env,
        e: u32,
        inner: Size,
        vertical: bool,
        spacing: f64,
        place: bool,
        origin: (f64, f64),
    ) -> Option<Answer> {
        let mut sizes = mem::take(&mut self.sizes);
        let mut flex = mem::take(&mut self.flex);
        let mut order = mem::take(&mut self.order);
        let found = self.stack_in(env, e, inner, vertical, spacing, place, origin, &mut sizes, &mut flex, &mut order);
        self.sizes = sizes;
        self.flex = flex;
        self.order = order;
        found
    }

    #[allow(clippy::too_many_arguments)]
    fn stack_in(
        &mut self,
        env: &mut Env,
        e: u32,
        inner: Size,
        vertical: bool,
        spacing: f64,
        place: bool,
        origin: (f64, f64),
        sizes: &mut Vec<Answer>,
        flex: &mut Vec<usize>,
        shrink: &mut Vec<usize>,
    ) -> Option<Answer> {
        let n = self.count(e);
        let scale = self.pixels();
        let main_avail = if vertical { inner.h } else { inner.w };
        let cross_avail = if vertical { inner.w } else { inner.h };
        let proposal =
            |main: f64| if vertical { Size { w: cross_avail, h: main } } else { Size { w: main, h: cross_avail } };
        let main_of = |a: &Answer| if vertical { a.h } else { a.w };
        let total_spacing = spacing * (n as f64 - 1.0);
        sizes.clear();
        sizes.resize(n, Answer::of(0.0, 0.0));
        flex.clear();
        shrink.clear();
        let mut used = total_spacing;
        let mut percent_fill = false;
        let mut waiting = false;
        if vertical || !main_avail.is_finite() {
            for (i, size) in sizes.iter_mut().enumerate() {
                let c = self.kid(e, i);
                if self.flexible(c, vertical) && main_avail.is_finite() {
                    flex.push(i);
                    continue;
                }
                let pm = self.percent_main(c, vertical, main_avail);
                if pm.is_finite() {
                    percent_fill = true;
                }
                match self.ask(env, c, proposal(pm)) {
                    Some(a) => *size = a,
                    None => {
                        waiting = true;
                        continue;
                    }
                }
                if self.kind(c) == NodeKind::Spacer && !self.fixed_spacer(c, vertical) {
                    flex.push(i);
                }
                used += main_of(&*size);
            }
            if waiting || self.has_scrolls_without_height {
                if waiting {
                    return None;
                }
                used = self.lower_what_scrolls(env, e, inner, main_avail, used, sizes, flex, shrink)?;
            }
        } else {
            for (i, size) in sizes.iter_mut().enumerate() {
                let c = self.kid(e, i);
                if self.flexible(c, false) {
                    flex.push(i);
                } else if self.rigid(c) {
                    let pm = self.percent_main(c, false, main_avail);
                    if pm.is_finite() {
                        percent_fill = true;
                    }
                    match self.ask(env, c, proposal(pm)) {
                        Some(a) => {
                            *size = a;
                            used += a.w;
                        }
                        None => waiting = true,
                    }
                } else {
                    shrink.push(i);
                }
            }
            for &i in shrink.iter() {
                let c = self.kid(e, i);
                match self.ask(env, c, proposal(INF)) {
                    Some(a) => sizes[i] = a,
                    None => waiting = true,
                }
            }
            if waiting {
                return None;
            }
            let ideal: f64 = shrink.iter().map(|&i| sizes[i].w).sum();
            let left = (main_avail - used).max(0.0);
            if ideal <= left {
                for &i in shrink.iter() {
                    let c = self.kid(e, i);
                    match self.ask(env, c, proposal(sizes[i].w)) {
                        Some(a) => sizes[i] = a,
                        None => waiting = true,
                    }
                }
                if waiting {
                    return None;
                }
                used += shrink.iter().map(|&i| sizes[i].w).sum::<f64>();
            } else if shrink.len() == 1 {
                let i = shrink[0];
                let c = self.kid(e, i);
                let a = self.ask(env, c, proposal(sizes[i].w.min(left)))?;
                sizes[i] = a;
                used += a.w;
            } else {
                used += self.share(env, e, sizes, shrink, left, proposal, false)?;
            }
        }
        if main_avail.is_finite() {
            let weight = |layout: &Layout, c: u32| {
                let g = layout.shape(c).grow;
                g.max(if layout.kind(c) == NodeKind::Spacer || g == 0.0 { 1.0 } else { 0.0 })
            };
            let mut spacers = 0.0;
            let mut total = 0.0;
            for &i in flex.iter() {
                let c = self.kid(e, i);
                if self.kind(c) == NodeKind::Spacer && vertical {
                    spacers += main_of(&sizes[i]);
                }
                total += weight(self, c);
            }
            let mut free = (main_avail - used + spacers).max(0.0);
            for &i in flex.iter() {
                if total <= 0.0 {
                    break;
                }
                let c = self.kid(e, i);
                let w = weight(self, c);
                let share = down(free * w / total, scale);
                let s = self.ask(env, c, proposal(share))?;
                let m = if self.kind(c) == NodeKind::Spacer { share } else { main_of(&s).max(share) };
                sizes[i] = if vertical { Answer { h: m, ..s } } else { Answer { w: m, ..s } };
                free = (free - m).max(0.0);
                total -= w;
            }
            used = total_spacing + sizes.iter().map(main_of).sum::<f64>();
        }
        let mut cross = sizes.iter().map(|a| if vertical { a.w } else { a.h }).fold(0.0, f64::max);
        let content_main = if percent_fill && used < main_avail { main_avail } else { used };
        let baseline = if vertical { Baseline::None } else { self.shape(e).baseline() };
        let line = |a: &Answer| match baseline {
            Baseline::Last => pick(a.last, a.h),
            _ => pick(a.first, a.h),
        };
        let mut ascent = 0.0f64;
        if baseline != Baseline::None {
            let mut descent = 0.0f64;
            for a in sizes.iter() {
                let b = line(a);
                ascent = ascent.max(b);
                descent = descent.max(a.h - b);
            }
            cross = cross.max(ascent + descent);
        }
        let align = self.shape(e).alignment(if vertical { 0 } else { 1 });
        let cross_box = if cross_avail.is_finite() { cross_avail } else { cross };
        let axis = if vertical { 0 } else { 1 };
        let own_of =
            |layout: &Layout, c: u32| layout.shape(c).align_self.map_or(align, |a| if axis == 0 { a.0 } else { a.1 });
        let fills = |layout: &Layout, c: u32, own: Side| {
            let s = layout.shape(c);
            own == Side::Stretch
                || (if vertical { s.max_width } else { s.max_height }) == Some(INF)
                || layout.kind(c) == NodeKind::Divider
        };
        if place {
            let free = if main_avail.is_finite() { main_avail - used } else { 0.0 };
            let mut pos = 0.0;
            let (mut extra, mut gaps) = (0.0, 0usize);
            if free > 0.0 && flex.is_empty() {
                match self.shape(e).justify {
                    Justify::Start => {}
                    Justify::End => pos = free,
                    Justify::Between => (extra, gaps) = (free, n - 1),
                    Justify::Center => pos = down(free / 2.0, scale),
                }
            }
            for (i, s) in sizes.iter().enumerate() {
                let c = self.kid(e, i);
                let mut gap = spacing;
                if gaps > 0 {
                    let share = down(extra / gaps as f64, scale);
                    gap += share;
                    extra -= share;
                    gaps -= 1;
                }
                let own = own_of(self, c);
                let fill = fills(self, c, own);
                if vertical {
                    let w = if fill { cross_box } else { s.w };
                    let x = offset(scale, own, cross_box - w);
                    self.put(c, origin.0 + x, origin.1 + pos, w, s.h);
                    pos += s.h + gap;
                } else if baseline != Baseline::None && self.shape(c).align_self.is_none() {
                    self.put(c, origin.0 + pos, origin.1 + ascent - line(s), s.w, s.h);
                    pos += s.w + gap;
                } else {
                    let h = if fill { cross_box } else { s.h };
                    let y = offset(scale, own, cross_box - h);
                    self.put(c, origin.0 + pos, origin.1 + y, s.w, h);
                    pos += s.w + gap;
                }
            }
        }
        let (first, last) = if vertical {
            let lead = sizes[..n - 1].iter().map(|a| a.h + spacing).sum::<f64>();
            (sizes[0].first, lead + sizes[n - 1].last)
        } else if baseline != Baseline::None {
            let mut first = f64::NAN;
            let mut last = f64::NAN;
            for a in sizes.iter() {
                let top = ascent - line(a);
                if !a.first.is_nan() {
                    first = if first.is_nan() { top + a.first } else { first.min(top + a.first) };
                }
                if !a.last.is_nan() {
                    last = if last.is_nan() { top + a.last } else { last.max(top + a.last) };
                }
            }
            (first, last)
        } else {
            let c = self.kid(e, 0);
            let a = sizes[0];
            let own = own_of(self, c);
            let top = if fills(self, c, own) { 0.0 } else { offset(scale, own, cross_box - a.h) };
            (top + a.first, top + a.last)
        };
        Some(if vertical {
            Answer { w: cross, h: content_main, first, last }
        } else {
            Answer { w: content_main, h: cross, first, last }
        })
    }

    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn lower_what_scrolls(
        &mut self,
        env: &mut Env,
        e: u32,
        inner: Size,
        most: f64,
        used: f64,
        sizes: &mut [Answer],
        flex: &[usize],
        shrink: &mut Vec<usize>,
    ) -> Option<f64> {
        if used <= most + 1e-6 {
            return Some(used);
        }
        let start = self.tasks.last().map_or(0, |task| match task {
            Task::Size { start, .. } | Task::Place { start, .. } => *start as usize,
        });
        self.recall_scrolls(start);
        shrink.extend((0..sizes.len()).filter(|i| {
            let c = self.kid(e, *i);
            !flex.contains(i) && self.shape(c).height_part.is_none() && self.nodes[c as usize].scrolls_if_lower()
        }));
        let others = used - shrink.iter().map(|&i| sizes[i].h).sum::<f64>();
        let left = (most - others).max(0.0);
        let shared = self.share(env, e, sizes, shrink, left, |h| Size { w: inner.w, h }, true)?;
        Some(others + shared)
    }

    #[allow(clippy::too_many_arguments)]
    fn share(
        &mut self,
        env: &mut Env,
        e: u32,
        sizes: &mut [Answer],
        shrink: &mut [usize],
        left: f64,
        proposal: impl Fn(f64) -> Size,
        vertical: bool,
    ) -> Option<f64> {
        let scale = self.pixels();
        let main_of = |a: &Answer| if vertical { a.h } else { a.w };
        let priority = |layout: &Layout, i: usize| layout.shape(layout.kid(e, i)).priority;
        shrink.sort_by(|&a, &b| {
            priority(self, b)
                .total_cmp(&priority(self, a))
                .then(main_of(&sizes[a]).total_cmp(&main_of(&sizes[b])))
                .then(a.cmp(&b))
        });
        let mut remaining = left;
        let mut used = 0.0;
        let total = shrink.len();
        let mut count = total;
        let mut group_end = 0;
        for position in 0..total {
            if position == group_end {
                let p = priority(self, shrink[position]);
                group_end += 1;
                while group_end < total && priority(self, shrink[group_end]) == p {
                    group_end += 1;
                }
            }
            let lower = total - group_end;
            let among = if vertical { group_end - position } else { count };
            let is_last = lower > 0 && lower == count - 1;
            let share = if is_last { remaining } else { down(remaining / among as f64, scale) }.max(0.0);
            if vertical && main_of(&sizes[shrink[position]]) > share {
                shrink[position..group_end].sort_unstable();
            }
            let i = shrink[position];
            let wanted = main_of(&sizes[i]);
            if !vertical || wanted > share {
                sizes[i] = self.ask(env, self.kid(e, i), proposal(wanted.min(share)))?;
            }
            remaining -= main_of(&sizes[i]);
            used += main_of(&sizes[i]);
            count -= 1;
        }
        Some(used)
    }

    pub(super) fn overlay(
        &mut self,
        env: &mut Env,
        e: u32,
        inner: Size,
        place: bool,
        origin: (f64, f64),
    ) -> Option<Answer> {
        let n = self.count(e);
        let mut sizes = mem::take(&mut self.sizes);
        sizes.clear();
        let mut waiting = false;
        for i in 0..n {
            let c = self.kid(e, i);
            match self.ask(env, c, inner) {
                Some(a) => sizes.push(a),
                None => {
                    waiting = true;
                    sizes.push(Answer::of(0.0, 0.0));
                }
            }
        }
        if waiting {
            self.sizes = sizes;
            return None;
        }
        let w = sizes.iter().map(|a| a.w).fold(0.0, f64::max);
        let h = sizes.iter().map(|a| a.h).fold(0.0, f64::max);
        let scale = self.pixels();
        let s = self.shapes[self.nodes[e as usize].shape as usize];
        let (ax, ay) = (s.alignment(0), s.alignment(1));
        let box_w = if inner.w.is_finite() { inner.w } else { w };
        let box_h = if inner.h.is_finite() { inner.h } else { h };
        if place {
            for (i, a) in sizes.iter().enumerate() {
                let c = self.kid(e, i);
                let cs = self.shape(c);
                let cw = if cs.max_width == Some(INF) { box_w } else { a.w };
                let ch = if cs.max_height == Some(INF) { box_h } else { a.h };
                let (sx, sy) = cs.align_self.unwrap_or((ax, ay));
                self.put(
                    c,
                    origin.0 + offset(scale, sx, inner.w - cw),
                    origin.1 + offset(scale, sy, inner.h - ch),
                    cw,
                    ch,
                );
            }
        }
        let a0 = sizes[0];
        let top = offset(scale, ay, inner.h - a0.h);
        self.sizes = sizes;
        Some(Answer { w, h, first: top + a0.first, last: top + a0.last })
    }

    pub(super) fn fits(
        &mut self,
        env: &mut Env,
        e: u32,
        inner: Size,
        place: bool,
        origin: (f64, f64),
    ) -> Option<Answer> {
        let n = self.count(e);
        let mut choice = n - 1;
        let mut chosen = Answer::of(0.0, 0.0);
        for i in 0..n {
            let c = self.kid(e, i);
            if i + 1 < n && inner.w.is_finite() {
                let natural = self.ask(env, c, Size { w: INF, h: INF })?;
                if natural.w > inner.w + 0.5 {
                    continue;
                }
            }
            choice = i;
            chosen = self.ask(env, c, Size { w: inner.w, h: INF })?;
            break;
        }
        let c = self.kid(e, choice);
        if inner.h.is_finite() {
            let fill = self.shape(c).max_height == Some(INF)
                || (self.nodes[e as usize].parent != NONE
                    && self.kind(self.nodes[e as usize].parent) == NodeKind::Vstack
                    && self.flexible(c, true));
            if fill {
                let a = self.ask(env, c, inner)?;
                chosen = Answer { w: a.w, h: inner.h, ..a };
            } else if chosen.h > inner.h {
                chosen = self.ask(env, c, inner)?;
            }
        }
        if place {
            let node = &mut self.nodes[e as usize];
            if node.choice != choice as u32 {
                node.choice = choice as u32;
            }
            for i in 0..n {
                let k = self.kid(e, i);
                let lost = i != choice;
                if self.nodes[k as usize].lost != lost {
                    self.nodes[k as usize].lost = lost;
                    self.choices = true;
                }
                if lost {
                    self.put(k, origin.0, origin.1, 0.0, 0.0);
                } else {
                    let w = if self.shape(k).max_width == Some(INF) && inner.w.is_finite() {
                        inner.w
                    } else {
                        chosen.w.min(if inner.w.is_finite() { inner.w } else { chosen.w })
                    };
                    self.put(k, origin.0, origin.1, w, chosen.h);
                }
            }
        }
        Some(chosen)
    }
}
