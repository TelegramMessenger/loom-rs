use super::shape::{Shape, Side};
use super::{Answer, Env, INF, Layout, NONE, ON_A_PAGE, Rect, Size};
use crate::NodeKind;

#[derive(Clone, Copy, Debug)]
pub(super) struct Turning {
    item: u32,
    id: u64,
    place: f64,
    height: f64,
    least: f64,
    most: f64,
    caught: Option<(f64, f64)>,
    to: Option<(f64, f64)>,
}

#[derive(Clone, Copy)]
enum End {
    Page(f64),
    Height(f64),
}

fn ends_around(x: f64, turning: Option<&Turning>) -> (End, End, f64) {
    let caught = turning.and_then(|t| t.caught);
    if let (Some((from, height)), Some((to, _))) = (caught, turning.and_then(|t| t.to))
        && from != to
        && (from.min(to)..=from.max(to)).contains(&x)
    {
        return (End::Height(height), End::Page(to), (x - from) / (to - from));
    }
    let (before, after) = (x.floor(), x.ceil());
    match caught {
        Some((at, height)) if before < at && at < after => {
            if x < at {
                (End::Page(before), End::Height(height), (x - before) / (at - before))
            } else {
                (End::Height(height), End::Page(after), (x - at) / (after - at))
            }
        }
        _ => (End::Page(before), End::Page(after), x - before),
    }
}

impl Layout {
    fn turning_at(&self, e: u32) -> Option<Result<usize, usize>> {
        Some(self.extra.as_deref()?.turning.binary_search_by_key(&e, |t| t.item))
    }

    fn turning(&self, e: u32) -> Option<&Turning> {
        let at = self.turning_at(e)?.ok()?;
        self.extra.as_deref()?.turning.get(at).filter(|t| t.id == self.nodes[e as usize].id)
    }

    fn turning_mut(&mut self, e: u32) -> Option<&mut Turning> {
        let id = self.nodes[e as usize].id;
        let at = self.turning_at(e)?.ok()?;
        self.extra.as_deref_mut()?.turning.get_mut(at).filter(|t| t.id == id)
    }

    pub(super) fn follows_its_page(&self, e: u32) -> bool {
        self.turning(e).is_some()
    }

    fn turning_or_new(&mut self, e: u32) -> &mut Turning {
        let id = self.nodes[e as usize].id;
        let at = self.turning_at(e).unwrap_or(Err(0));
        let turning = &mut self.extra.get_or_insert_default().turning;
        let new = Turning { item: e, id, place: 0.0, height: 0.0, least: 0.0, most: INF, caught: None, to: None };
        let at = match at {
            Ok(at) => {
                if turning[at].id != id {
                    turning[at] = new;
                }
                at
            }
            Err(at) => {
                turning.insert(at, new);
                at
            }
        };
        &mut turning[at]
    }

    pub(super) fn forget_turnings_of_what_went(&mut self) {
        if let Some(extra) = self.extra.as_deref_mut() {
            extra.turning.retain(|turning| self.nodes[turning.item as usize].live);
        }
    }

    fn forget_turning(&mut self, e: u32) {
        if let Some(Ok(at)) = self.turning_at(e)
            && let Some(extra) = self.extra.as_deref_mut()
        {
            extra.turning.remove(at);
        }
    }

    fn fills_the_height(&self, e: u32) -> bool {
        let s = self.shape(e);
        let parent = self.nodes[e as usize].parent;
        let grows =
            s.grow > 0.0 && (parent == NONE || !matches!(self.kind(parent), NodeKind::Hstack | NodeKind::Button));
        parent == NONE || grows || s.height_part.is_some() || [s.height, s.max_height].contains(&Some(INF))
    }

    fn has_a_height_of_its_own(&self, e: u32, width: f64) -> bool {
        let s = self.shape(e);
        s.height.is_some_and(f64::is_finite) || s.has_the_height_of_its_width(width)
    }

    fn is_asked_without_a_height(&self, mut e: u32) -> bool {
        loop {
            let parent = self.nodes[e as usize].parent;
            if parent == NONE {
                return self.height == INF;
            }
            let passes_its_own = match self.kind(parent) {
                NodeKind::Vstack => self.flexible(e, true) || self.shape(e).height_part.is_some(),
                NodeKind::Hstack | NodeKind::Button | NodeKind::Zstack | NodeKind::Group | NodeKind::Scene3D => true,
                _ => false,
            };
            if !passes_its_own {
                return true;
            }
            let s = self.shape(parent);
            if [s.height, s.max_height].into_iter().flatten().any(f64::is_finite) {
                return false;
            }
            e = parent;
        }
    }

    fn turns_with_its_pages(&self, e: u32, width: f64) -> bool {
        let n = &self.nodes[e as usize];
        let has_a_width = n.cache[..n.cached as usize].iter().any(|kept| kept.p.w.is_finite());
        let is_full = self.fills_the_height(e)
            && (self.shape(e).max_height.is_some_and(f64::is_finite) || !self.is_asked_without_a_height(e));
        !is_full && !self.has_a_height_of_its_own(e, if has_a_width { width } else { INF })
    }

    fn least_height_of_a_page(&self, e: u32) -> f64 {
        let s = self.shape(e);
        let inside = |h: f64| h - s.padding.v();
        let least = s.min_height.filter(|h| h.is_finite()).map_or(0.0, inside);
        let parent = self.nodes[e as usize].parent;
        if parent == NONE {
            return least;
        }
        let count = self.count(parent);
        let is_stretched = s.max_height == Some(INF);
        let beside = match self.kind(parent) {
            NodeKind::Grid => {
                let columns = self.shape(parent).columns as usize;
                let at = (0..count).find(|&i| self.kid(parent, i) == e).unwrap_or(0) / columns * columns;
                at..count.min(at + columns)
            }
            NodeKind::Hstack | NodeKind::Button
                if is_stretched
                    || s.align_self.map_or(self.shape(parent).alignment(1), |own| own.1) == Side::Stretch =>
            {
                0..count
            }
            NodeKind::Zstack | NodeKind::Group | NodeKind::Scene3D if is_stretched => 0..count,
            _ => return least,
        };
        let highest = beside.map(|i| self.kid(parent, i)).filter(|&other| other != e).map(|other| {
            let n = &self.nodes[other as usize];
            let natural = n.cache[..n.cached as usize].iter().filter(|kept| kept.p.h == INF).map(|kept| kept.a.h);
            natural.reduce(f64::min).unwrap_or(0.0)
        });
        least.max(inside(highest.fold(0.0, f64::max) - s.margin.map_or(0.0, |m| m.v())))
    }

    fn page_of(&self, e: u32, i: usize) -> u64 {
        let n = &self.nodes[self.kid(e, i) as usize];
        if n.lazy == NONE { i as u64 } else { n.row }
    }

    fn place_among_pages(&self, e: u32) -> f64 {
        let last = (self.page_count(e) - 1).max(0) as f64;
        match self.scrolls.get(self.nodes[e as usize].scroll as usize) {
            Some(s) if s.id == self.nodes[e as usize].id && !s.free && s.opened && s.page > 0.0 => {
                let x = (s.at / s.page).clamp(0.0, last);
                if (x - x.round()).abs() < ON_A_PAGE { x.round() } else { x }
            }
            _ => self.selected(e) as f64,
        }
    }

    fn height_among_pages(
        &mut self,
        e: u32,
        room: f64,
        mut ask: impl FnMut(&mut Layout, usize) -> Option<f64>,
    ) -> Option<f64> {
        let (from, to, part) = ends_around(self.place_among_pages(e), self.turning(e));
        let mut height_at = |end: End| {
            let page = match end {
                End::Height(height) => return Some(height.min(room)),
                End::Page(page) => page as u64,
            };
            let mut found = None;
            let mut waits = false;
            for i in 0..self.count(e) {
                if self.page_of(e, i) == page {
                    match ask(self, i) {
                        Some(h) => found = Some(h.max(found.unwrap_or(0.0))),
                        None => waits = true,
                    }
                }
            }
            if waits {
                return None;
            }
            let known = || {
                let turning = self.turning(e).filter(|_| (page as i64) < self.page_count(e))?;
                Some(turning.to.filter(|to| to.0 as u64 == page).map_or(turning.height, |to| to.1))
            };
            Some(found.or_else(known).unwrap_or(0.0).min(room))
        };
        let from = height_at(from);
        let to = if part > 0.0 { height_at(to) } else { from };
        let (from, to) = (from?, to?);
        Some(from + (to - from) * part)
    }

    fn room_for_pages(&self, e: u32) -> f64 {
        let mut room = self.highest();
        let mut at = self.nodes[e as usize].parent;
        while at != NONE {
            if self.kind(at) == NodeKind::Scroll {
                room = INF;
                break;
            }
            room = room.max(self.shape(at).tallest());
            at = self.nodes[at as usize].parent;
        }
        let s = self.shape(e);
        room.min(s.max_height.filter(|h| h.is_finite()).map_or(INF, |h| (h - s.padding.v()).max(0.0)))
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
        if w == INF {
            self.extra.get_or_insert_default().has_pages_without_a_width = true;
            w = self.at_most_the_room(e, w, self.widest_page(), Shape::broadest);
        }
        let p = Size { w, h: INF };
        if place {
            let mut limits = None;
            if self.turns_with_its_pages(e, w) {
                let sizes = self.batch(env, e, p)?;
                let room = self.room_for_pages(e);
                let x = self.place_among_pages(e);
                let now = self.height_among_pages(e, room, |_, i| Some(sizes[i].h));
                self.sizes = sizes;
                let now = now?;
                let to = self.turning(e).and_then(|t| t.to).map(|to| to.0);
                let there = to.and_then(|to| (0..self.count(e)).find(|&i| self.page_of(e, i) == to as u64));
                let there = there.map(|i| self.sizes[i].h);
                let given = self.least_height_of_a_page(e).min(h);
                let pixel = if x.fract() == 0.0 { 1e-6 } else { 1.0 / self.pixels() + 1e-6 };
                let resized = self.resized;
                let turning = self.turning_or_new(e);
                (turning.place, turning.height) = (x, now);
                turning.to = turning.to.map(|(to, height)| (to, there.unwrap_or(height)));
                if resized || h > turning.most {
                    turning.most = INF;
                }
                if resized || h < turning.least {
                    turning.least = 0.0;
                }
                if h - now > pixel {
                    turning.least = h;
                } else if now - h > pixel {
                    turning.most = h;
                }
                limits = Some((turning.least.max(given), turning.most.min(room.max(h))));
            } else {
                self.forget_turning(e);
            }
            for i in 0..self.count(e) {
                let c = self.kid(e, i);
                let page = self.page_of(e, i);
                let height = limits.map_or(h, |(least, most)| self.sizes[i].h.min(most).max(least));
                self.placed.push((c, Rect { x: origin.0 + page as f64 * w, y: origin.1, width: w, height }));
            }
            let count = self.page_count(e);
            let pad = self.shape(e).padding;
            self.record(e, count as f64 * w + pad.h(), h + pad.v(), w);
        } else if !self.has_a_height_of_its_own(e, inner.w) && (h == INF || !self.fills_the_height(e)) {
            self.has_scrolls_without_height = true;
            let room = self.room_for_pages(e);
            h = h.min(self.height_among_pages(e, room, |layout, i| Some(layout.ask(env, layout.kid(e, i), p)?.h))?);
        } else if h == INF {
            h = 0.0;
        }
        Some(Answer::of(w, h))
    }

    fn kept_height(&self, c: u32, p: Size) -> Option<f64> {
        self.kept(c, p).map(|at| self.nodes[c as usize].cache[at].a.h)
    }

    pub(super) fn turn_begins(&mut self, e: u32, to: Option<f64>) {
        if let Some(turning) = self.turning_mut(e) {
            turning.caught = to.map(|_| (turning.place, turning.height));
            turning.to = to.map(|to| (to.round(), turning.height));
        }
    }

    pub(super) fn turn_goes_on(&mut self, e: u32) {
        if self.turning(e).is_none() {
            return;
        }
        let k = self.nodes[e as usize].scroll as usize;
        let (at, rest, page) = (self.scrolls[k].at, self.scrolls[k].rest, self.scrolls[k].page);
        let x = self.place_among_pages(e);
        if page > 0.0
            && let Some(turning) = self.turning_mut(e)
        {
            match turning.to {
                Some((to, _)) if (rest - to * page).abs() > 0.5 => {
                    (turning.caught, turning.to) = (Some((turning.place, turning.height)), None);
                }
                Some(_) if at == rest => (turning.caught, turning.to) = (None, None),
                _ => {}
            }
            let has_left = |caught: f64| x <= caught.floor() || x >= caught.ceil();
            if turning.to.is_none() && turning.caught.is_some_and(|caught| has_left(caught.0)) {
                turning.caught = None;
            }
        }
        self.follow_the_turn(e);
    }

    fn was_asked_in_another_width(&self, e: u32, page: f64) -> bool {
        let (n, s) = (&self.nodes[e as usize], self.shape(e));
        let beside = s.padding.h() + s.margin.map_or(0.0, |m| m.h());
        n.cache[..n.cached as usize]
            .iter()
            .any(|kept| kept.p.h == INF && kept.p.w.is_finite() && (kept.a.w - beside - page).abs() > 1e-6)
    }

    pub(super) fn follow_the_turn(&mut self, e: u32) {
        let Some(&Turning { place, height, .. }) = self.turning(e) else { return };
        let room = self.room_for_pages(e);
        let page = self.scrolls[self.nodes[e as usize].scroll as usize].page;
        let p = Size { w: page, h: INF };
        let now = self.height_among_pages(e, room, |layout, i| layout.kept_height(layout.kid(e, i), p));
        let x = self.place_among_pages(e);
        let pixels = self.pixels();
        let is_as_high = now.is_some_and(|now| (now * pixels).round() == (height * pixels).round());
        if is_as_high && (x == place || !self.was_asked_in_another_width(e, page)) {
            if let Some(turning) = self.turning_mut(e) {
                turning.place = x;
            }
        } else if !self.remark.contains(&e) {
            self.remark.push(e);
        }
    }
}
