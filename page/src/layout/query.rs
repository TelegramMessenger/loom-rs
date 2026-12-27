use super::{Extent, FRAMED, INF, Lane, Layout, Lift, Move, NONE, Node, Rect, Sticky};
use crate::NodeKind;
use crate::items::Items;

impl Layout {
    pub fn measured(&self) -> (u64, u64) {
        (self.measured_items, self.measured_texts)
    }

    pub fn frame(&self, item: u32) -> Rect {
        self.nodes.get(item as usize).map_or(Rect::default(), |n| n.shown)
    }

    pub fn from_start(&self, item: u32, parent: u32) -> Rect {
        let frame = self.frame(item);
        match self.nodes.get(parent as usize).filter(|p| p.right_to_left()) {
            Some(p) => {
                let scale = self.pixels();
                Rect { x: ((frame.x - p.shown.width) * scale).round() / scale, ..frame }
            }
            None => frame,
        }
    }

    pub fn exact_frame(&self, item: u32) -> Rect {
        self.nodes.get(item as usize).map_or(Rect::default(), |n| n.frame)
    }

    pub fn right_to_left(&self, item: u32) -> bool {
        self.nodes.get(item as usize).is_some_and(Node::right_to_left)
    }

    fn around(&self, item: u32) -> Option<&Node> {
        let parent = if item == self.root { self.top } else { self.nodes.get(item as usize)?.parent };
        self.nodes.get(parent as usize).filter(|_| parent != item)
    }

    pub fn turned(&self, item: u32) -> bool {
        self.around(item).is_some_and(Node::right_to_left)
    }

    pub fn reach(&self, item: u32) -> f64 {
        let Some(n) = self.nodes.get(item as usize) else { return 0.0 };
        match self.around(item).filter(|p| p.right_to_left()) {
            Some(p) => p.shown.width - n.shown.x,
            None => n.shown.x + n.shown.width,
        }
    }

    pub fn text_width(&self, item: u32) -> f64 {
        self.nodes.get(item as usize).map_or(INF, |n| n.text_box.width)
    }

    pub fn text_box(&self, item: u32) -> Rect {
        self.nodes.get(item as usize).map_or(Rect { x: 0.0, y: 0.0, width: INF, height: 0.0 }, |n| n.text_box)
    }

    pub fn content_box(&self, item: u32) -> Rect {
        let Some(n) = self.nodes.get(item as usize) else { return Rect::default() };
        let pad = self.shapes[n.shape as usize].padding;
        Rect {
            x: if n.right_to_left() { pad.trailing } else { pad.leading },
            y: pad.top,
            width: (n.shown.width - pad.h()).max(0.0),
            height: (n.shown.height - pad.v()).max(0.0),
        }
    }

    pub fn framed(&self) -> &[u32] {
        &self.framed
    }

    pub fn turns(&self) -> bool {
        self.turns
    }

    pub fn flipped(&self) -> &[(u32, f64)] {
        self.shifts.as_deref().map_or(&[], |s| &s.flipped)
    }

    pub fn shifted(&self) -> &[u32] {
        self.shifts.as_deref().map_or(&[], |s| &s.shifted)
    }

    pub fn is_framed(&self, item: u32) -> bool {
        self.nodes.get(item as usize).is_some_and(|n| n.has(self.tick, FRAMED))
    }

    pub fn watch_widths(&mut self, watches: bool) {
        self.watches = watches;
    }

    pub fn shown(&self, item: u32) -> bool {
        self.nodes.get(item as usize).is_none_or(|n| !n.lost)
    }

    pub fn choices_changed(&self) -> bool {
        self.choices
    }

    pub fn extent(&self, item: u32) -> Option<Extent> {
        let n = self.nodes.get(item as usize)?;
        let s = self.scrolls.get(n.scroll as usize)?;
        let e = s.extent;
        let d = s.shift;
        if !(s.id == n.id && !s.free && s.laid) {
            return None;
        }
        if self.turned_scroll(item) {
            let w = n.frame.width;
            return Some(Extent {
                min: 0.0 - e.max,
                max: 0.0 - e.min,
                ready_from: w - e.ready_to,
                ready_to: w - e.ready_from,
            });
        }
        Some(Extent { min: e.min - d, max: e.max - d, ready_from: e.ready_from - d, ready_to: e.ready_to - d })
    }

    pub(super) fn turned_scroll(&self, item: u32) -> bool {
        let n = &self.nodes[item as usize];
        n.kind == NodeKind::Hscroll && n.right_to_left()
    }

    pub fn lifted(&self, item: u32) -> f64 {
        let parent = self.nodes.get(item as usize).map_or(NONE, |n| n.parent);
        if parent == NONE || !self.nodes[parent as usize].kind.is_scroll() { 0.0 } else { self.shift(parent) }
    }

    pub fn shift(&self, item: u32) -> f64 {
        let n = &self.nodes[item as usize];
        self.scrolls
            .get(n.scroll as usize)
            .filter(|s| s.item == item && s.id == n.id && !s.free)
            .map_or(0.0, |s| s.shift)
    }

    pub fn sticky(&self, item: u32) -> Option<Sticky> {
        self.nodes.get(item as usize).and_then(|n| n.sticky.as_deref().copied())
    }

    pub fn lifts(&self) -> &[(u32, Lift)] {
        self.lifts.as_deref().map_or(&[], |l| &l.placed)
    }

    pub fn lift(&self, item: u32) -> Option<Lift> {
        self.lifts.as_deref()?.placed.iter().find(|l| l.0 == item).map(|l| l.1)
    }

    pub fn set_lifts(&mut self, lifts: &[(u32, Lift)]) {
        if self.lifts.is_none() && lifts.is_empty() {
            return;
        }
        let l = self.lifts.get_or_insert_with(Box::default);
        if l.placed == lifts {
            return;
        }
        for &(item, lift) in &l.placed {
            if !lifts.iter().any(|n| n.0 == item && n.1 == lift) {
                l.changed.push(item);
            }
        }
        for &(item, _) in lifts {
            if !l.placed.iter().any(|n| n.0 == item) {
                l.changed.push(item);
            }
        }
        l.placed.clear();
        l.placed.extend_from_slice(lifts);
        l.changed.sort_unstable();
        l.changed.dedup();
    }

    pub fn reordered(&mut self, item: u32, from: u64, to: u64) {
        self.inserted.push((item, from.min(to), from.max(to) + 1));
        self.slid = item;
    }

    pub fn relifted(&self) -> &[u32] {
        self.lifts.as_deref().map_or(&[], |l| &l.changed)
    }

    pub fn row_tops(&self, items: &Items, row: u32, out: &mut Vec<u32>) {
        out.clear();
        out.extend_from_slice(items.children(row));
        let mut at = 0;
        while at < out.len() {
            let c = out[at];
            match self.nodes.get(c as usize).filter(|n| n.live && n.id == items.id(c)) {
                Some(n) if self.shapes[n.shape as usize].hidden => {
                    out.swap_remove(at);
                }
                Some(n) if !n.transparent() => at += 1,
                _ => {
                    out.swap_remove(at);
                    out.extend_from_slice(items.children(c));
                }
            }
        }
        out.sort_unstable_by(|a, b| self.nodes[*a as usize].frame.y.total_cmp(&self.nodes[*b as usize].frame.y));
    }

    fn container_around(&self, item: u32) -> Option<u32> {
        let mut container = item;
        while self.nodes.get(container as usize)?.transparent() {
            container = self.nodes[container as usize].parent;
        }
        Some(container)
    }

    fn stack_around(&self, item: u32) -> Option<u32> {
        let container = self.container_around(item)?;
        let n = &self.nodes[container as usize];
        let down = match n.kind {
            NodeKind::Vstack | NodeKind::Scroll => true,
            NodeKind::List => !self.shapes[n.shape as usize].grid,
            _ => false,
        };
        down.then_some(container)
    }

    pub fn stacks_down(&self, rows: u32) -> bool {
        self.stack_around(rows).is_some()
    }

    pub fn stack_across(&self, rows: u32) -> Option<u32> {
        let container = self.container_around(rows)?;
        let kind = self.nodes[container as usize].kind;
        matches!(kind, NodeKind::Hstack | NodeKind::Hscroll | NodeKind::Hlist).then_some(container)
    }

    pub fn lane(&self, tops: &[u32]) -> Option<Lane> {
        let &first = tops.first()?;
        let container = self.stack_around(self.nodes[first as usize].parent)?;
        if !self.in_tree(first) {
            return None;
        }
        let scroll = self.owner(first);
        let vertical = scroll != NONE && self.nodes[scroll as usize].kind == NodeKind::Scroll;
        let k = if vertical { self.nodes[scroll as usize].scroll as usize } else { usize::MAX };
        let live = k != usize::MAX && self.scrolls.get(k).is_some() && self.live_scroll(k);
        let space = if live { scroll } else { container };
        let (begin, end) = if live && container == scroll {
            let shape = &self.shapes[self.nodes[scroll as usize].shape as usize];
            (shape.inset_top, self.scrolls[k].content.h - shape.inset_bottom)
        } else {
            let top = if space == container { 0.0 } else { self.within(container, space).1 };
            (top, top + self.nodes[container as usize].frame.height)
        };
        let (mut low, mut high) = (begin, end);
        let (mut offset, mut shift) = (0.0, 0.0);
        if live {
            shift = self.scrolls[k].shift;
            let n = &self.nodes[scroll as usize];
            let shape = &self.shapes[n.shape as usize];
            offset = self.scrolls[k].at;
            low = low.max(offset + shape.inset_top);
            high = high.min(offset + n.frame.height - shape.inset_bottom);
        }
        let scroll = if live { self.nodes[scroll as usize].id } else { 0 };
        Some(Lane {
            stack: container,
            space,
            scroll,
            offset,
            shift,
            low,
            high,
            begin,
            end,
            base: self.top_in_window(space),
        })
    }

    fn top_in_window(&self, e: u32) -> f64 {
        let mut y = self.nodes[e as usize].frame.y;
        let mut at = self.nodes[e as usize].parent;
        while at != NONE {
            let n = &self.nodes[at as usize];
            let scrolled = if n.kind == NodeKind::Scroll { self.scrolls.get(n.scroll as usize) } else { None };
            y += n.frame.y - scrolled.map_or(0.0, |s| s.at);
            at = n.parent;
        }
        y
    }

    pub fn row_under_place(&self, rows: u32, space: u32, y: f64) -> Option<(u64, f64)> {
        let r = self.regions.iter().position(|g| !g.free && g.item == rows && g.columns <= 1)?;
        let (first, ..) = self.row_place(space, r, 0)?;
        let row = self.regions[r].heights.row_at(y - first, self.row_gap(self.regions[r].host));
        let (top, height, _) = self.row_place(space, r, row)?;
        Some((row, top + height / 2.0))
    }

    pub fn span(&self, tops: &[u32], space: u32) -> Option<(f64, f64)> {
        let mut span: Option<(f64, f64)> = None;
        for &t in tops {
            let y = self.within(t, space).1;
            let end = y + self.nodes[t as usize].frame.height;
            span = Some(span.map_or((y, end), |(a, b)| (a.min(y), b.max(end))));
        }
        span
    }

    pub fn place_in(&self, item: u32, space: u32) -> (f64, f64) {
        self.within(item, space)
    }

    pub fn extended(&self) -> &[u32] {
        &self.extended
    }

    pub fn stuck(&self) -> &[u32] {
        &self.stuck
    }

    pub fn take_moves(&mut self, into: &mut Vec<Move>) {
        for mut m in self.moves.drain(..) {
            let n = &self.nodes[m.item as usize];
            if let Some(s) = self.scrolls.get(n.scroll as usize).filter(|s| s.id == m.id) {
                m.to = s.rest.min(s.extent.max).max(0.0) - s.shift;
                if n.kind == NodeKind::Hscroll && n.right_to_left() {
                    m.to = 0.0 - m.to;
                }
            }
            into.push(m);
        }
    }

    pub fn take_bounced(&mut self, into: &mut Vec<(u32, i64)>) {
        into.append(&mut self.bounced);
    }
}
