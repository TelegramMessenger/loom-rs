use std::mem;

use super::shape::{Shape, draws_inside, half_down, measured, whole};
use super::{
    Answer, Asked, CACHED, CHECKED, Entry, Env, FIRST_KEPT_SCROLLS, INF, Layout, MARKED, MOVED, NONE, RETEXT, Rect,
    Size, Task,
};
use crate::NodeKind;
use crate::drawing::Content;

impl Layout {
    pub(super) fn settle(&mut self, env: &mut Env) {
        let mut dirty = mem::take(&mut self.dirty);
        dirty.retain(|d| self.nodes[d.1 as usize].live);
        for d in &mut dirty {
            let mut depth = 0;
            let mut at = self.nodes[d.1 as usize].parent;
            while at != NONE {
                depth += 1;
                at = self.nodes[at as usize].parent;
            }
            d.0 = depth;
        }
        for &(_, e) in &dirty {
            self.clear(e);
        }
        let mut levels = mem::take(&mut self.levels);
        for (depth, e) in dirty.drain(..) {
            if levels.len() <= depth as usize {
                levels.resize_with(depth as usize + 1, Vec::new);
            }
            levels[depth as usize].push(e);
        }
        for depth in (0..levels.len()).rev() {
            let mut level = mem::take(&mut levels[depth]);
            level.sort_unstable_by(|a, b| b.cmp(a));
            for x in level.drain(..) {
                if self.nodes[x as usize].has(self.tick, CHECKED) {
                    continue;
                }
                self.nodes[x as usize].set(self.tick, CHECKED);
                let parent = self.nodes[x as usize].parent;
                if parent == NONE || depth == 0 || self.unchanged(env, x) {
                    continue;
                }
                if !self.nodes[parent as usize].has(self.tick, MARKED) {
                    self.nodes[parent as usize].set(self.tick, MARKED);
                    self.clear(parent);
                }
                levels[depth - 1].push(parent);
            }
            levels[depth] = level;
        }
        self.levels = levels;
        self.dirty = dirty;
    }

    fn unchanged(&mut self, env: &mut Env, x: u32) -> bool {
        let saved = self.nodes[x as usize].saved;
        if saved == NONE || self.kind(x) == NodeKind::Fits {
            return false;
        }
        let old = self.saved[saved as usize];
        if old.overflow || old.count == 0 {
            return false;
        }
        for k in 0..old.count as usize {
            let Entry { p, a } = old.entries[k];
            let b = self.size_now(env, x, p);
            if !a.same(&b) {
                return false;
            }
            if self.has_scrolls_without_height
                && p.h == INF
                && self.scrolled_if_lower(x, p) != Some(old.scrolls & FIRST_KEPT_SCROLLS << k != 0)
            {
                return false;
            }
        }
        true
    }

    pub(super) fn size_now(&mut self, env: &mut Env, e: u32, p: Size) -> Answer {
        if let Some(a) = self.lookup(e, p) {
            return a;
        }
        self.tasks.push(Task::Size { e, p, slot: NONE, start: NONE });
        self.drive(env);
        self.lookup(e, p).unwrap_or_else(|| Answer::of(0.0, 0.0))
    }

    fn lookup(&mut self, e: u32, p: Size) -> Option<Answer> {
        let at = self.kept(e, p)?;
        let n = &mut self.nodes[e as usize];
        let entry = n.cache[at];
        if entry.p.w == INF {
            n.asked |= 1 << at;
        }
        Some(entry.a)
    }

    pub(super) fn kept(&self, e: u32, p: Size) -> Option<usize> {
        let n = &self.nodes[e as usize];
        let s = &self.shapes[n.shape as usize];
        let fixed_w = s.width.is_some_and(f64::is_finite);
        let fixed_h = s.height.is_some_and(f64::is_finite);
        let boxed = s.boxed();
        let natural = n.kind == NodeKind::Text && s.width.is_none() && s.max_width.is_none() && !boxed;
        let free_h =
            n.kind == NodeKind::Text && s.height.is_none() && s.max_height.is_none() && s.aspect.is_none() && !boxed;
        n.cache[..n.cached as usize].iter().position(|&Entry { p: m, a }| {
            m == p
                || !boxed && (m.w == p.w || fixed_w) && (m.h == p.h || fixed_h)
                || natural && m.w == INF && p.w >= a.w && (m.h == p.h || free_h)
                || free_h && m.w == p.w
        })
    }

    fn remember(&mut self, e: u32, p: Size, a: Answer) {
        let tick = self.tick;
        let n = &mut self.nodes[e as usize];
        if let Some(at) = n.cache[..n.cached as usize].iter().position(|x| x.p == p) {
            n.cache[at].a = a;
            return;
        }
        let at = if (n.cached as usize) < CACHED {
            n.cached += 1;
            n.cached as usize - 1
        } else {
            n.overflow = true;
            n.make_room(tick)
        };
        n.cache[at] = Entry { p, a };
        n.spared &= !(1 << at);
        n.asked = n.asked & !(1 << at) | u8::from(p.w == INF) << at;
    }

    pub(super) fn drive(&mut self, env: &mut Env) {
        while let Some(&task) = self.tasks.last() {
            let top = self.tasks.len() - 1;
            let start = match task {
                Task::Size { start, .. } | Task::Place { start, .. } => start,
            };
            let start = if start == NONE {
                let s = self.log.len() as u32;
                match &mut self.tasks[top] {
                    Task::Size { start, .. } | Task::Place { start, .. } => *start = s,
                }
                s
            } else {
                start
            };
            self.cursor = start as usize;
            self.wanted.clear();
            self.placed.clear();
            match task {
                Task::Size { e, p, slot, .. } => {
                    let kept = self.lookup(e, p);
                    let found = match kept {
                        Some(a) => Some(a),
                        None => self.size_run(env, e, p),
                    };
                    match found {
                        Some(a) => {
                            self.remember(e, p, a);
                            if self.has_scrolls_without_height && p.h == INF && kept.is_none() {
                                self.note_scrolls(e, p, start as usize);
                            }
                            self.log.truncate(start as usize);
                            self.tasks.pop();
                            if slot != NONE {
                                let asked = &mut self.log[slot as usize];
                                asked.a = a;
                                asked.pending = false;
                            }
                        }
                        None => self.wait(),
                    }
                }
                Task::Place { e, .. } => match self.place_run(env, e) {
                    Some(()) => {
                        self.log.truncate(start as usize);
                        self.tasks.pop();
                        self.after_place(e);
                    }
                    None => self.wait(),
                },
            }
        }
    }

    fn wait(&mut self) {
        for k in (0..self.wanted.len()).rev() {
            let at = self.wanted[k];
            let asked = self.log[at as usize];
            self.tasks.push(Task::Size { e: asked.child, p: asked.p, slot: at, start: NONE });
        }
    }

    pub(super) fn ask(&mut self, env: &mut Env, c: u32, p: Size) -> Option<Answer> {
        if self.cursor < self.log.len() {
            let asked = self.log[self.cursor];
            if asked.child == c && asked.p == p {
                self.cursor += 1;
                return if asked.pending { None } else { Some(asked.a) };
            }
            self.log.truncate(self.cursor);
        }
        let found = match self.lookup(c, p) {
            Some(a) => Some(a),
            None if self.nodes[c as usize].kids.1 == 0 => {
                let a = self.size_run(env, c, p).unwrap_or_else(|| Answer::of(0.0, 0.0));
                self.remember(c, p, a);
                if self.has_scrolls_without_height && p.h == INF {
                    self.note_scrolls(c, p, self.log.len());
                }
                Some(a)
            }
            None => None,
        };
        self.cursor += 1;
        match found {
            Some(a) => {
                self.log.push(Asked { child: c, p, a, pending: false });
                Some(a)
            }
            None => {
                self.wanted.push(self.log.len() as u32);
                self.log.push(Asked { child: c, p, a: Answer::of(0.0, 0.0), pending: true });
                None
            }
        }
    }

    pub(super) fn put(&mut self, c: u32, x: f64, y: f64, width: f64, height: f64) {
        self.placed.push((c, Rect { x, y, width, height }));
    }

    fn after_place(&mut self, e: u32) {
        let n = &mut self.nodes[e as usize];
        n.laid = Size { w: n.frame.width, h: n.frame.height };
        n.needs_place = false;
        n.subtree = false;
        let (turned, across) = (n.right_to_left(), n.frame.width);
        let placed = mem::take(&mut self.placed);
        for &(c, r) in placed.iter().rev() {
            let margin = self.shapes[self.nodes[c as usize].shape as usize].margin;
            let f = match margin {
                Some(m) => Rect {
                    x: r.x + m.leading,
                    y: r.y + m.top,
                    width: (r.width - m.h()).max(0.0),
                    height: (r.height - m.v()).max(0.0),
                },
                None => r,
            };
            let mut f = self.on_pixels(f);
            if turned {
                f.x = across - f.x - f.width;
            }
            let n = &mut self.nodes[c as usize];
            let resized = !n.placed || n.laid.w != f.width || n.laid.h != f.height;
            let changed = n.frame != f || !n.placed;
            n.frame = f;
            n.placed = true;
            let again = resized || n.needs_place || n.subtree;
            if changed {
                self.moved_node(c);
            }
            if again {
                self.tasks.push(Task::Place { e: c, start: NONE });
            }
        }
        self.placed = placed;
    }

    pub(super) fn moved_node(&mut self, e: u32) {
        let n = &mut self.nodes[e as usize];
        if !n.has(self.tick, MOVED) {
            n.set(self.tick, MOVED);
            self.moved.push(e);
        }
    }

    pub(super) fn kid(&self, e: u32, i: usize) -> u32 {
        self.kids[self.nodes[e as usize].kids.0 as usize + i]
    }

    pub(super) fn count(&self, e: u32) -> usize {
        self.nodes[e as usize].kids.1 as usize
    }

    pub(super) fn kind(&self, e: u32) -> NodeKind {
        self.nodes[e as usize].kind
    }

    pub(super) fn shape(&self, e: u32) -> &Shape {
        &self.shapes[self.nodes[e as usize].shape as usize]
    }

    pub(super) fn intern(&mut self, template: u32, shape: &Shape) -> u32 {
        let recent = self.recent_shapes.get(template as usize).copied().unwrap_or(NONE);
        let at = if recent != NONE && self.shape_uses[recent as usize] > 0 && self.raw[recent as usize] == *shape {
            recent
        } else if *shape == self.raw[0] {
            0
        } else {
            let rounded = shape.rounded(self.pixels(), self.halves_up);
            let at = match self.free_shapes.pop() {
                Some(at) => {
                    self.raw[at as usize] = *shape;
                    self.shapes[at as usize] = rounded;
                    at
                }
                None => {
                    self.raw.push(*shape);
                    self.shapes.push(rounded);
                    self.shape_uses.push(0);
                    (self.shapes.len() - 1) as u32
                }
            };
            if template != NONE {
                if self.recent_shapes.len() <= template as usize {
                    self.recent_shapes.resize(template as usize + 1, NONE);
                }
                self.recent_shapes[template as usize] = at;
            }
            at
        };
        self.shape_uses[at as usize] += 1;
        at
    }

    pub(super) fn release(&mut self, at: u32) {
        let uses = &mut self.shape_uses[at as usize];
        *uses = uses.saturating_sub(1);
        if *uses == 0 && at != 0 {
            self.free_shapes.push(at);
        }
    }

    pub(super) fn set_shape(&mut self, e: u32, template: u32, shape: &Shape) {
        let at = self.intern(template, shape);
        let old = mem::replace(&mut self.nodes[e as usize].shape, at);
        self.release(old);
    }

    fn size_run(&mut self, env: &mut Env, e: u32, p: Size) -> Option<Answer> {
        self.measured_items += 1;
        let s = self.shapes[self.nodes[e as usize].shape as usize];
        let mut q = p;
        let (mut width, mut height) = (s.width, s.height);
        if let Some(m) = s.margin {
            q.w = (p.w - m.h()).max(0.0);
            q.h = (p.h - m.v()).max(0.0);
        }
        if let Some(f) = s.width_part
            && q.w.is_finite()
        {
            width = Some(half_down(q.w * f, self.pixels()));
        }
        if let Some(f) = s.height_part
            && q.h.is_finite()
        {
            height = Some(half_down(q.h * f, self.pixels()));
        }
        let mut a = self.size_in(env, e, &s, q, width, height)?;
        if let Some(m) = s.margin {
            a.w = (a.w + m.h()).max(0.0);
            a.h = (a.h + m.v()).max(0.0);
            a.first += m.top;
            a.last += m.top;
        }
        let measured = self.count(e) == 0 && measured(self.kind(e));
        a.w = self.pixel(a.w, measured);
        a.h = self.pixel(a.h, measured);
        Some(a)
    }

    #[cold]
    #[inline(never)]
    fn note_scrolls(&mut self, e: u32, p: Size, start: usize) {
        self.recall_scrolls(start);
        let scrolls = !self.shape(e).gives_its_height(p.w)
            && match self.kind(e) {
                NodeKind::Scroll => true,
                NodeKind::Hscroll if self.shape(e).pager => true,
                NodeKind::Fits => {
                    let chosen = self.log[start..].iter().rfind(|asked| asked.p.h == INF);
                    chosen.is_some_and(|asked| self.nodes[asked.child as usize].scrolls_if_lower())
                }
                NodeKind::Vstack
                | NodeKind::Hstack
                | NodeKind::Zstack
                | NodeKind::Group
                | NodeKind::Button
                | NodeKind::Scene3D
                | NodeKind::Hscroll => {
                    (0..self.count(e)).any(|i| self.nodes[self.kid(e, i) as usize].scrolls_if_lower())
                }
                _ => false,
            };
        let n = &mut self.nodes[e as usize];
        if let Some(at) = n.cache[..n.cached as usize].iter().position(|x| x.p == p) {
            n.keep_if_it_scrolls(at, scrolls);
        }
    }

    pub(super) fn recall_scrolls(&mut self, start: usize) {
        for k in start..self.log.len() {
            let Asked { child, p, .. } = self.log[k];
            if p.h == INF
                && let Some(scrolls) = self.scrolled_if_lower(child, p)
            {
                self.nodes[child as usize].scroll_if_lower(scrolls);
            }
        }
    }

    pub(super) fn scrolled_if_lower(&self, e: u32, p: Size) -> Option<bool> {
        let n = &self.nodes[e as usize];
        self.kept(e, p).map(|at| n.cache[at].p.h == INF && n.bits & FIRST_KEPT_SCROLLS << at != 0)
    }

    pub(super) fn at_most_the_room(&self, e: u32, length: f64, mut room: f64, given_by: fn(&Shape) -> f64) -> f64 {
        let mut at = self.nodes[e as usize].parent;
        while length > room && at != NONE {
            room = room.max(given_by(self.shape(at)));
            at = self.nodes[at as usize].parent;
        }
        length.min(room)
    }

    pub(super) fn pixels(&self) -> f64 {
        if self.scale > 0.0 && self.scale.is_finite() { self.scale } else { 1.0 }
    }

    pub(super) fn whole(&self, v: f64) -> f64 {
        whole(v, self.pixels(), self.halves_up)
    }

    pub(super) fn gap(&self, spacing: Option<f64>, otherwise: f64) -> f64 {
        spacing.unwrap_or_else(|| self.whole(otherwise))
    }

    fn pixel(&self, v: f64, up: bool) -> f64 {
        if !v.is_finite() || v == INF {
            return v;
        }
        let scale = self.pixels();
        if up { (v * scale - 1e-6).ceil() / scale } else { (v * scale).round() / scale }
    }

    fn on_pixels(&self, r: Rect) -> Rect {
        let scale = self.pixels();
        let at = |v: f64| if v.is_finite() { (v * scale).round() / scale } else { v };
        Rect { x: at(r.x), y: at(r.y), width: at(r.width).max(0.0), height: at(r.height).max(0.0) }
    }

    fn size_in(
        &mut self,
        env: &mut Env,
        e: u32,
        s: &Shape,
        p: Size,
        width: Option<f64>,
        height: Option<f64>,
    ) -> Option<Answer> {
        let pad = s.padding;
        let mut inner = p;
        if let Some(w) = width
            && w.is_finite()
        {
            inner.w = w;
        }
        if let Some(w) = s.max_width
            && w.is_finite()
        {
            inner.w = inner.w.min(w);
        }
        if let Some(h) = height
            && h.is_finite()
        {
            inner.h = h;
        }
        if let Some(h) = s.max_height
            && h.is_finite()
        {
            inner.h = inner.h.min(h);
        }
        inner.w = (inner.w - pad.h()).max(0.0);
        inner.h = (inner.h - pad.v()).max(0.0);
        let content = self.arrange(env, e, inner, false)?;
        let mut w = content.w + pad.h();
        let mut h = content.h + pad.v();
        match width {
            Some(fw) => {
                w = if fw.is_finite() {
                    fw
                } else if p.w.is_finite() {
                    p.w
                } else {
                    w
                }
            }
            None if s.max_width == Some(INF) && p.w.is_finite() => w = w.max(p.w),
            None => {}
        }
        match height {
            Some(fh) => {
                h = if fh.is_finite() {
                    fh
                } else if p.h.is_finite() {
                    p.h
                } else {
                    h
                }
            }
            None if s.max_height == Some(INF) && p.h.is_finite() => h = h.max(p.h),
            None => {}
        }
        let held = |v: f64, least: Option<f64>, most: Option<f64>, offered: f64| {
            let mut v = v;
            if let Some(m) = most
                && m.is_finite()
            {
                v = v.min(m);
            }
            match least {
                Some(m) if m.is_finite() => v.max(m),
                Some(_) if offered.is_finite() => v.max(offered),
                _ => v,
            }
        };
        let held_w = |v: f64| held(v, s.min_width, s.max_width, p.w);
        let held_h = |v: f64| held(v, s.min_height, s.max_height, p.h);
        let scale = self.pixels();
        let fills_w = width.is_none() && s.max_width == Some(INF) && p.w.is_finite();
        let fills_h = height.is_none() && s.max_height == Some(INF) && p.h.is_finite();
        match s.aspect.filter(|&a| a > 0.0) {
            Some(a)
                if height.is_none()
                    && (width.is_some()
                        || fills_w
                        || (!fills_h && (content.h == 0.0 || self.square_by_default(e, p)))) =>
            {
                w = held_w(w);
                h = half_down(w / a, scale);
                let c = held_h(h);
                if c != h {
                    h = c;
                    w = half_down(h * a, scale);
                }
            }
            Some(a) if width.is_none() && (height.is_some() || fills_h) => {
                h = held_h(h);
                w = half_down(h * a, scale);
                let c = held_w(w);
                if c != w {
                    w = c;
                    h = half_down(w / a, scale);
                }
            }
            _ => {
                w = held_w(w);
                h = held_h(h);
            }
        }
        Some(Answer { w: w.max(0.0), h: h.max(0.0), first: content.first + pad.top, last: content.last + pad.top })
    }

    fn square_by_default(&self, e: u32, offered: Size) -> bool {
        !offered.h.is_finite() && matches!(self.kind(e), NodeKind::Rect | NodeKind::Circle | NodeKind::Particles)
    }

    fn place_run(&mut self, env: &mut Env, e: u32) -> Option<()> {
        let n = &self.nodes[e as usize];
        let f = n.frame;
        let pad = self.shapes[n.shape as usize].padding;
        let inner = Size { w: (f.width - pad.h()).max(0.0), h: (f.height - pad.v()).max(0.0) };
        let full = n.needs_place || n.laid.w != f.width || n.laid.h != f.height;
        if !full {
            let turned = n.right_to_left();
            for i in 0..self.count(e) {
                let c = self.kid(e, i);
                let k = &self.nodes[c as usize];
                if k.needs_place || k.subtree {
                    let mut r = k.frame;
                    if turned {
                        r.x = f.width - r.x - r.width;
                    }
                    self.placed.push((c, r));
                }
            }
            for k in 0..self.placed.len() {
                let (c, r) = self.placed[k];
                if let Some(m) = self.shapes[self.nodes[c as usize].shape as usize].margin {
                    self.placed[k].1 =
                        Rect { x: r.x - m.leading, y: r.y - m.top, width: r.width + m.h(), height: r.height + m.v() };
                }
            }
            return Some(());
        }
        if draws_inside(n.kind) && (n.kind == NodeKind::Text || self.count(e) == 0) {
            let tick = self.tick;
            let n = &mut self.nodes[e as usize];
            let x = if n.right_to_left() { pad.trailing } else { pad.leading };
            let place = Rect { x, y: pad.top, width: inner.w, height: inner.h };
            if n.text_box != place {
                n.text_box = place;
                n.set(tick, RETEXT);
                self.moved_node(e);
            }
            return Some(());
        }
        if self.count(e) == 0 && !n.kind.is_scroll() {
            return Some(());
        }
        self.arrange(env, e, inner, true).map(|_| ())
    }

    fn arrange(&mut self, env: &mut Env, e: u32, inner: Size, place: bool) -> Option<Answer> {
        let s = self.shapes[self.nodes[e as usize].shape as usize];
        let origin = (s.padding.leading, s.padding.top);
        let kind = self.kind(e);
        let empty = self.count(e) == 0;
        match kind {
            NodeKind::Vstack
            | NodeKind::Hstack
            | NodeKind::Button
            | NodeKind::Fits
            | NodeKind::Zstack
            | NodeKind::Group
                if empty =>
            {
                Some(Answer::of(0.0, 0.0))
            }
            NodeKind::Scene3D if empty && !s.scene => Some(Answer::of(0.0, 0.0)),
            NodeKind::Vstack => self.stack(env, e, inner, true, self.gap(s.spacing, 8.0), place, origin),
            NodeKind::Hstack => self.stack(env, e, inner, false, self.gap(s.spacing, 8.0), place, origin),
            NodeKind::Button => self.stack(env, e, inner, false, self.gap(s.spacing, 6.0), place, origin),
            NodeKind::List if s.grid => self.grid_list(env, e, inner, place, origin),
            NodeKind::List => self.list(env, e, inner, place, origin, false),
            NodeKind::Hlist => self.list(env, e, inner, place, origin, true),
            NodeKind::Fits => self.fits(env, e, inner, place, origin),
            NodeKind::Scroll => self.scroll(env, e, inner, place, origin),
            NodeKind::Hscroll if s.pager => self.pages(env, e, inner, place, origin),
            NodeKind::Hscroll => self.hscroll(env, e, inner, place, origin),
            NodeKind::Grid => self.grid(env, e, inner, place, origin),
            NodeKind::Wrap => self.wrap(env, e, inner, place, origin),
            NodeKind::Scene3D if s.scene => Some(Answer::of(
                if inner.w.is_finite() { inner.w } else { 320.0 },
                if inner.h.is_finite() { inner.h } else { 320.0 },
            )),
            NodeKind::Zstack | NodeKind::Group | NodeKind::Scene3D => self.overlay(env, e, inner, place, origin),
            _ => Some(self.leaf(env, e, inner)),
        }
    }

    fn leaf(&mut self, env: &mut Env, e: u32, inner: Size) -> Answer {
        let kind = self.kind(e);
        let look = env.drawing.look_of(e);
        let fill_w = |fallback: f64| if inner.w.is_finite() { inner.w } else { fallback };
        let mut asked = |fallback: Answer| -> Answer {
            match look.and_then(|l| env.host.measure(l, inner.w, inner.h)) {
                Some((w, h)) if w.is_finite() && h.is_finite() => Answer::of(w.max(0.0), h.max(0.0)),
                _ => fallback,
            }
        };
        match kind {
            NodeKind::Text => match look.map(|l| &l.content) {
                Some(Content::Text(t)) => {
                    self.measured_texts += 1;
                    let m = env.host.measure_text(t, inner.w);
                    let ok = |v: f64| if v.is_finite() { v.max(0.0) } else { 0.0 };
                    let line = |v: f64| if v.is_finite() { v } else { f64::NAN };
                    Answer { w: ok(m.width), h: ok(m.height), first: line(m.baseline), last: line(m.last_baseline) }
                }
                _ => Answer::of(0.0, 0.0),
            },
            NodeKind::Image => asked(Answer::of(0.0, 0.0)),
            NodeKind::Media if self.shape(e).height.is_none() => asked(Answer::of(0.0, 0.0)),
            NodeKind::Toggle => asked(Answer::of(44.0, 24.0)),
            NodeKind::CheckBox | NodeKind::RadioButton | NodeKind::Spinner => asked(Answer::of(20.0, 20.0)),
            NodeKind::Slider => asked(Answer::of(fill_w(160.0), 22.0)),
            NodeKind::Progress => asked(Answer::of(fill_w(160.0), 6.0)),
            NodeKind::Segments => {
                let count = match look.map(|l| &l.content) {
                    Some(Content::Control(c)) => c.titles.len().max(1),
                    _ => 1,
                };
                let compact = self.shape(e).compact;
                asked(Answer::of(count as f64 * 68.0 + 6.0, if compact { 30.0 } else { 40.0 }))
            }
            NodeKind::ComboBox => asked(Answer::of(64.0, 32.0)),
            NodeKind::TextField => asked(Answer::of(fill_w(200.0), 28.0)),
            NodeKind::SearchField => asked(Answer::of(fill_w(200.0), 30.0)),
            NodeKind::Divider => {
                let parent = self.nodes[e as usize].parent;
                let across = parent != NONE
                    && matches!(
                        self.kind(parent),
                        NodeKind::Hstack | NodeKind::Hlist | NodeKind::Hscroll | NodeKind::Wrap | NodeKind::Button
                    );
                if across {
                    Answer::of(1.0, if inner.h.is_finite() { inner.h } else { 16.0 })
                } else {
                    Answer::of(fill_w(0.0), 1.0)
                }
            }
            NodeKind::Rect | NodeKind::Circle | NodeKind::Particles => {
                let w = if inner.w.is_finite() {
                    inner.w
                } else if inner.h.is_finite() {
                    inner.h
                } else {
                    0.0
                };
                let h = if inner.h.is_finite() { inner.h } else { w };
                let s = self.shape(e);
                if kind == NodeKind::Circle && (s.width.is_none() || s.height.is_none()) {
                    let d = w.min(h);
                    Answer::of(d, d)
                } else {
                    Answer::of(w, h)
                }
            }
            _ => Answer::of(0.0, 0.0),
        }
    }

    pub(super) fn fixed_spacer(&self, c: u32, vertical: bool) -> bool {
        let s = self.shape(c);
        self.kind(c) == NodeKind::Spacer && (if vertical { s.height } else { s.width }).is_some_and(f64::is_finite)
    }

    pub(super) fn flexible(&self, c: u32, vertical: bool) -> bool {
        let mut at = c;
        let mut stack_end = 0usize;
        let mut pending: [u32; 16] = [NONE; 16];
        loop {
            let s = self.shape(at);
            if !self.fixed_spacer(at, vertical)
                && (self.kind(at) == NodeKind::Spacer
                    || s.grow > 0.0
                    || (if vertical { s.max_height } else { s.max_width }) == Some(INF))
            {
                return true;
            }
            if vertical && self.kind(at) == NodeKind::Fits && !self.fixed_spacer(at, vertical) {
                for i in 0..self.count(at) {
                    if stack_end < pending.len() {
                        pending[stack_end] = self.kid(at, i);
                        stack_end += 1;
                    }
                }
            }
            if stack_end == 0 {
                return false;
            }
            stack_end -= 1;
            at = pending[stack_end];
        }
    }

    pub(super) fn rigid(&self, c: u32) -> bool {
        let s = self.shape(c);
        matches!(
            self.kind(c),
            NodeKind::Image
                | NodeKind::Toggle
                | NodeKind::CheckBox
                | NodeKind::RadioButton
                | NodeKind::Spinner
                | NodeKind::Circle
                | NodeKind::Media
                | NodeKind::Segments
                | NodeKind::ComboBox
        ) || s.width.is_some_and(f64::is_finite)
            || s.width_part.is_some()
    }

    pub(super) fn percent_main(&self, c: u32, vertical: bool, main: f64) -> f64 {
        let s = self.shape(c);
        if (if vertical { s.height_part } else { s.width_part }).is_some() { main } else { INF }
    }
}
