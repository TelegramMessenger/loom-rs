use std::mem;

use super::shape::{Shape, down, whole};
use super::{Answer, Env, INF, Layout, NONE, OpenRow, Size};
use crate::heights::Heights;
use crate::items::Items;

fn columns(room: f64, n: usize, scale: f64) -> (f64, usize) {
    let base = down(room / n as f64, scale);
    let extra = (((room - base * n as f64) * scale).round().max(0.0) as usize).min(n);
    (base, extra)
}

fn column(base: f64, extra: usize, n: usize, spacing: f64, j: usize, scale: f64) -> (f64, f64) {
    let wide = (j + extra).saturating_sub(n - 1).min(1) as f64;
    let before = (j + extra).saturating_sub(n) as f64;
    (j as f64 * (base + spacing) + before / scale, base + wide / scale)
}

pub(super) fn pick(a: f64, b: f64) -> f64 {
    if a.is_nan() { b } else { a }
}

pub(super) fn in_order(measured: &[(u32, u64, f64)], from: usize, region: u32, row: u64) -> Option<usize> {
    let at = from + measured.get(from..)?.iter().position(|m| m.0 == region)?;
    (measured[at].1 == row).then_some(at)
}

impl Layout {
    fn batch(&mut self, env: &mut Env, e: u32, p: Size) -> Option<Vec<Answer>> {
        let mut sizes = mem::take(&mut self.sizes);
        sizes.clear();
        let mut waiting = false;
        for i in 0..self.count(e) {
            let c = self.kid(e, i);
            match self.ask(env, c, p) {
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
        Some(sizes)
    }

    pub(super) fn list(
        &mut self,
        env: &mut Env,
        e: u32,
        inner: Size,
        place: bool,
        origin: (f64, f64),
        across: bool,
    ) -> Option<Answer> {
        let spacing = self.shape(e).spacing.unwrap_or(0.0);
        let width = if across { inner.h } else { inner.w };
        let p = if across { Size { w: INF, h: width } } else { Size { w: width, h: INF } };
        let sizes = self.batch(env, e, p)?;
        let mut y = 0.0;
        let mut most = 0.0f64;
        self.open_rows.clear();
        let (mut first, mut last) = (f64::NAN, f64::NAN);
        let mut hosted = false;
        for (i, a) in sizes.iter().enumerate() {
            let c = self.kid(e, i);
            let tag = (self.nodes[c as usize].lazy, self.nodes[c as usize].row);
            hosted |= tag.0 != NONE;
            y = self.enter_row(tag, y, if i > 0 { spacing } else { 0.0 }, spacing, 1, place);
            let (main, cross) = if across { (a.w, a.h) } else { (a.h, a.w) };
            if place {
                let cross = if width.is_finite() { width } else { cross };
                if across {
                    self.put(c, origin.0 + y, origin.1, main, cross);
                } else {
                    self.put(c, origin.0, origin.1 + y, cross, main);
                }
            }
            if i == 0 {
                first = y + a.first;
            }
            last = y + a.last;
            y += main;
            most = most.max(cross);
        }
        y = self.enter_row((NONE, 0), y, 0.0, spacing, 1, place);
        if !hosted {
            y += self.unbuilt_rows(env.items, e, y, spacing, place);
        }
        let cross = if width.is_finite() { width } else { most };
        self.sizes = sizes;
        Some(if across { Answer::of(y, cross) } else { Answer { w: cross, h: y, first, last } })
    }

    fn unbuilt_rows(&mut self, items: &Items, host: u32, start: f64, spacing: f64, place: bool) -> f64 {
        let stamp = self.stamp;
        let mut height = 0.0;
        for region in &mut self.regions {
            if region.free || region.host != host || region.heights.is_empty() {
                continue;
            }
            let live = self.nodes.get(region.item as usize).is_some_and(|n| n.live && n.id == region.id);
            if !live || items.lazy(region.item).is_none() {
                continue;
            }
            if place {
                region.start = start + height;
                region.placed = stamp;
            }
            if region.parent.0 == NONE {
                height += region.heights.offset(region.heights.len(), spacing);
            }
        }
        height
    }

    #[inline]
    fn enter_row(&mut self, tag: (u32, u64), y: f64, gap: f64, spacing: f64, columns: u64, place: bool) -> f64 {
        match self.open_rows.last_mut() {
            None if tag.0 == NONE => y + gap,
            Some(open) if open.region == tag.0 && columns == 1 && tag.1 == open.row + 1 => {
                if place {
                    self.measured.push((open.region, open.row, y - open.top));
                }
                (open.row, open.top) = (tag.1, y + gap);
                y + gap
            }
            _ => self.enter_any_row(tag, y, gap, spacing, columns, place),
        }
    }

    fn enter_any_row(&mut self, tag: (u32, u64), mut y: f64, gap: f64, spacing: f64, columns: u64, place: bool) -> f64 {
        let (scale, halves_up) = (self.pixels(), self.halves_up);
        match self.open_rows.last_mut() {
            Some(open) if open.region == tag.0 => {
                let row = tag.1 / columns;
                if row == open.row {
                    return y + gap;
                }
                if place {
                    self.measured.push((open.region, open.row, y - open.top));
                }
                y += gap;
                if row > open.row + 1 {
                    let heights = &self.regions[tag.0 as usize].heights;
                    y = whole(
                        y + heights.offset(row, spacing) - heights.offset(open.row + 1, spacing),
                        scale,
                        halves_up,
                    );
                }
                (open.row, open.top) = (row, y);
                return y;
            }
            _ => {}
        }
        let mut path = mem::take(&mut self.row_path);
        path.clear();
        let mut at = tag;
        while at.0 != NONE {
            path.push((at.0, at.1 / columns));
            at = self.regions[at.0 as usize].parent;
        }
        path.reverse();
        let shared = self.open_rows.iter().zip(&path).take_while(|(o, p)| (o.region, o.row) == **p).count();
        let mut left = None;
        while self.open_rows.len() > shared
            && let Some(open) = self.open_rows.pop()
        {
            if place {
                self.measured.push((open.region, open.row, y - open.top));
            }
            if self.open_rows.len() == shared && path.get(shared).is_some_and(|p| p.0 == open.region) {
                left = Some(open.row);
            } else {
                y = whole(y + self.rows_after(open.region, open.row, spacing), scale, halves_up);
            }
        }
        y += gap;
        for &(region, row) in &path[shared..] {
            let stamp = self.stamp;
            let r = &mut self.regions[region as usize];
            if r.columns != columns {
                r.columns = columns;
                r.heights = Heights::new(r.list.len.div_ceil(columns));
            }
            if let Some(last) = left.take() {
                if row > last + 1 {
                    y = whole(
                        y + r.heights.offset(row, spacing) - r.heights.offset(last + 1, spacing),
                        scale,
                        halves_up,
                    );
                }
            } else {
                if place {
                    r.start = y;
                    r.placed = stamp;
                }
                y = whole(y + r.heights.offset(row, spacing), scale, halves_up);
            }
            self.open_rows.push(OpenRow { region, row, top: y });
        }
        self.row_path = path;
        y
    }

    fn rows_after(&self, region: u32, row: u64, spacing: f64) -> f64 {
        let heights = &self.regions[region as usize].heights;
        heights.offset(heights.len(), spacing) - heights.offset(row + 1, spacing)
    }

    pub(super) fn grid_list(
        &mut self,
        env: &mut Env,
        e: u32,
        inner: Size,
        place: bool,
        origin: (f64, f64),
    ) -> Option<Answer> {
        let s = self.shapes[self.nodes[e as usize].shape as usize];
        let spacing = self.gap(s.spacing, 8.0);
        let row_spacing = s.row_spacing.unwrap_or(spacing);
        let scale = self.pixels();
        let mut w = if inner.w.is_finite() {
            inner.w
        } else {
            s.columns as f64 * self.whole(80.0) + spacing * (s.columns as f64 - 1.0)
        };
        if let Some(fixed) = s.width
            && fixed.is_finite()
        {
            w = w.min((fixed - s.padding.h()).max(0.0));
        }
        let mut columns_of = s.columns as usize;
        if s.min_cell_width > 0.0 {
            columns_of = (((w + spacing) / (s.min_cell_width + spacing)).floor() as i64).clamp(1, 64) as usize;
        }
        let (cell, extra) = columns((w - spacing * (columns_of as f64 - 1.0)).max(0.0), columns_of, scale);
        let p = Size { w: cell, h: if s.cell_height > 0.0 { s.cell_height } else { INF } };
        let mut sizes = self.batch(env, e, p)?;
        for (k, size) in sizes.iter_mut().enumerate() {
            let c = self.kid(e, k);
            if self.spans(c) {
                let Some(a) = self.ask(env, c, Size { w, h: INF }) else {
                    self.sizes = sizes;
                    return None;
                };
                *size = a;
            }
        }
        let mut y = 0.0;
        let mut k = 0;
        self.open_rows.clear();
        while k < sizes.len() {
            let c = self.kid(e, k);
            let region = self.nodes[c as usize].lazy;
            let line = |l: &Layout, j: usize| {
                let n = &l.nodes[l.kid(e, j) as usize];
                (n.lazy, if n.lazy == NONE { 0 } else { n.row / columns_of as u64 })
            };
            let tag = line(self, k);
            let spans = self.spans(c);
            let mut end = k + 1;
            while !spans && end < sizes.len() && end - k < columns_of && (region == NONE || line(self, end) == tag) {
                let next = self.kid(e, end);
                if region == NONE && (self.nodes[next as usize].lazy != NONE || self.spans(next)) {
                    break;
                }
                end += 1;
            }
            let row = (region, self.nodes[c as usize].row);
            y = self.enter_row(row, y, if k > 0 { row_spacing } else { 0.0 }, row_spacing, columns_of as u64, place);
            let h = if spans {
                sizes[k].h
            } else if s.cell_height > 0.0 {
                s.cell_height
            } else {
                sizes[k..end].iter().map(|a| a.h).fold(0.0, f64::max)
            };
            if place {
                for (j, a) in sizes.iter().enumerate().take(end).skip(k) {
                    let c = self.kid(e, j);
                    let n = &self.nodes[c as usize];
                    let column_at = if n.lazy == NONE { j - k } else { (n.row % columns_of as u64) as usize };
                    let (x, width) = column(cell, extra, columns_of, spacing, column_at, scale);
                    let room = if spans { w } else { width };
                    let cw = if self.shape(c).width.is_none() { room } else { a.w.min(room) };
                    self.put(c, origin.0 + x, origin.1 + y, cw, a.h);
                }
            }
            y += h;
            k = end;
        }
        y = self.enter_row((NONE, 0), y, 0.0, row_spacing, columns_of as u64, place);
        self.sizes = sizes;
        Some(Answer::of(w, y.max(0.0)))
    }

    fn spans(&self, c: u32) -> bool {
        let shape = self.shape(c);
        self.nodes[c as usize].lazy == NONE && (shape.section || shape.sticky != 0)
    }

    pub(super) fn grid(
        &mut self,
        env: &mut Env,
        e: u32,
        inner: Size,
        place: bool,
        origin: (f64, f64),
    ) -> Option<Answer> {
        let s = self.shapes[self.nodes[e as usize].shape as usize];
        let n = s.columns as usize;
        let spacing = self.gap(s.spacing, 8.0);
        let scale = self.pixels();
        let width = if inner.w.is_finite() { inner.w } else { n as f64 * self.whole(80.0) };
        let (cell, extra) = columns((width - spacing * (n as f64 - 1.0)).max(0.0), n, scale);
        let sizes = self.batch(env, e, Size { w: cell, h: INF })?;
        let mut y = 0.0;
        let mut k = 0;
        while k < sizes.len() {
            let end = sizes.len().min(k + n);
            let h = sizes[k..end].iter().map(|a| a.h).fold(0.0, f64::max);
            if place {
                for j in k..end {
                    let c = self.kid(e, j);
                    let (x, w) = column(cell, extra, n, spacing, j - k, scale);
                    self.put(c, origin.0 + x, origin.1 + y, w, h);
                }
            }
            y += h + spacing;
            k = end;
        }
        self.sizes = sizes;
        Some(Answer::of(width, (y - spacing).max(0.0)))
    }

    pub(super) fn wrap(
        &mut self,
        env: &mut Env,
        e: u32,
        inner: Size,
        place: bool,
        origin: (f64, f64),
    ) -> Option<Answer> {
        let spacing = self.gap(self.shape(e).spacing, 6.0);
        let limit = if inner.w.is_finite() { inner.w } else { f64::MAX };
        let sizes = self.batch(env, e, Size { w: inner.w, h: INF })?;
        let (mut x, mut y, mut line, mut most) = (0.0, 0.0, 0.0f64, 0.0f64);
        for (i, a) in sizes.iter().enumerate() {
            if x > 0.0 && x + a.w > limit {
                y += line + spacing;
                x = 0.0;
                line = 0.0;
            }
            if place {
                let c = self.kid(e, i);
                self.put(c, origin.0 + x, origin.1 + y, a.w, a.h);
            }
            x += a.w + spacing;
            line = line.max(a.h);
            most = most.max(x - spacing);
        }
        self.sizes = sizes;
        Some(Answer::of(most, y + line))
    }

    pub(super) fn scroll(
        &mut self,
        env: &mut Env,
        e: u32,
        inner: Size,
        place: bool,
        origin: (f64, f64),
    ) -> Option<Answer> {
        let sizes = self.batch(env, e, Size { w: inner.w, h: INF })?;
        let own = *self.shape(e);
        let mut y = own.inset_top;
        let mut w = 0.0f64;
        if place && inner.h.is_finite() && own.bottom {
            let mut total = own.inset_top + own.inset_bottom;
            let mut fills = false;
            for (i, a) in sizes.iter().enumerate() {
                total += a.h;
                fills |= self.shape(self.kid(e, i)).max_height == Some(INF);
            }
            if !fills {
                y += (inner.h - total).max(0.0);
            }
        }
        for (i, a) in sizes.iter().enumerate() {
            let c = self.kid(e, i);
            let s = self.shape(c);
            let fills = s.max_height == Some(INF) && inner.h.is_finite();
            let h = if fills { a.h.max(inner.h - y - own.inset_bottom) } else { a.h };
            if place {
                let cw = if inner.w.is_finite() {
                    a.w.max(if s.max_width == Some(INF) { inner.w } else { a.w })
                } else {
                    a.w
                };
                self.put(c, origin.0, origin.1 + y, cw, h);
            }
            y += h;
            w = w.max(a.w);
        }
        self.sizes = sizes;
        y += own.inset_bottom;
        if place {
            self.record(e, w, y + own.padding.v(), 0.0);
        }
        let h = if inner.h.is_finite() {
            inner.h
        } else {
            self.has_scrolls_without_height = true;
            self.at_most_the_room(e, y, self.highest(), Shape::tallest)
        };
        Some(Answer::of(if inner.w.is_finite() { inner.w } else { w }, h))
    }

    pub(super) fn hscroll(
        &mut self,
        env: &mut Env,
        e: u32,
        inner: Size,
        place: bool,
        origin: (f64, f64),
    ) -> Option<Answer> {
        let sizes = self.batch(env, e, Size { w: INF, h: inner.h })?;
        let mut x = 0.0;
        let mut h = 0.0f64;
        for (i, a) in sizes.iter().enumerate() {
            let c = self.kid(e, i);
            let ch = if self.shape(c).max_height == Some(INF) && inner.h.is_finite() { inner.h } else { a.h };
            if place {
                self.put(c, origin.0 + x, origin.1, a.w, ch);
            }
            x += a.w;
            h = h.max(ch);
        }
        self.sizes = sizes;
        if place {
            let pad = self.shape(e).padding;
            self.record(e, x + pad.h(), if inner.h.is_finite() { inner.h } else { h } + pad.v(), 0.0);
        }
        let w = if inner.w.is_finite() { inner.w } else { self.at_most_the_room(e, x, self.widest(), Shape::broadest) };
        Some(Answer::of(w, if inner.h.is_finite() { inner.h } else { h }))
    }

    pub(super) fn pages(
        &mut self,
        env: &mut Env,
        e: u32,
        inner: Size,
        place: bool,
        origin: (f64, f64),
    ) -> Option<Answer> {
        let (mut w, mut h) = (inner.w, inner.h);
        let region = self.pages_in(e);
        if let Some(r) = region
            && !place
        {
            self.regions[r].is_whole |= !w.is_finite() || !h.is_finite();
        }
        if !w.is_finite() || !h.is_finite() {
            let sizes = self.batch(env, e, inner)?;
            let most_w = sizes.iter().map(|a| a.w).fold(0.0, f64::max);
            let most_h = sizes.iter().map(|a| a.h).fold(0.0, f64::max);
            self.sizes = sizes;
            if !w.is_finite() {
                w = most_w;
            }
            if !h.is_finite() {
                h = most_h;
            }
        }
        if place {
            for i in 0..self.count(e) {
                let c = self.kid(e, i);
                let page = if region.is_some() { self.nodes[c as usize].row } else { i as u64 };
                self.put(c, origin.0 + page as f64 * w, origin.1, w, h);
            }
            let count = self.page_count(e);
            let pad = self.shape(e).padding;
            self.record(e, count as f64 * w + pad.h(), h + pad.v(), w);
        }
        Some(Answer::of(w, h))
    }
}
