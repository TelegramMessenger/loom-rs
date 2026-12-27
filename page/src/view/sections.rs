use super::View;
use super::radios::Page;
use super::spoken::Speech;
use crate::drawing::Drawing;
use crate::items::{Cx, Items, Plans};

#[derive(Clone, Copy, Debug)]
struct Place {
    item: u32,
    place: u64,
    places: u64,
}

#[derive(Clone, Copy)]
struct Loop {
    at: u32,
    before: u64,
    len: u64,
}

#[derive(Default)]
pub(super) struct Places {
    found: Vec<Place>,
    loops: Vec<Loop>,
    by_section: bool,
    walk: Vec<u32>,
    views: Vec<(u32, bool)>,
}

impl Places {
    pub(super) fn of(&self, items: &Items, list: u32, item: u32) -> (u64, u64) {
        if self.by_section {
            let at = self.found.binary_search_by_key(&item, |p| p.item);
            return at.map_or((0, 0), |at| (self.found[at].place, self.found[at].places));
        }
        let mut row = item;
        while row != list && !items.is_row(row) {
            row = items.parent(row);
        }
        let around = if row == list { None } else { self.loops.iter().find(|l| l.at == items.parent(row)) };
        let all = self.loops.last().map_or(0, |l| l.before + l.len);
        around.map_or((0, 0), |l| (l.before + items.row_index(row) + 1, all))
    }

    fn find_loops(&mut self, items: &Items, drawing: &Drawing, plans: &Plans, list: u32) {
        let Places { loops, walk, .. } = self;
        loops.clear();
        walk.clear();
        walk.push(list);
        let mut before = 0;
        while let Some(item) = walk.pop() {
            let children = items.children(item);
            let lazy = items.lazy(item);
            if lazy.is_some() || children.first().is_some_and(|&c| items.is_row(c)) {
                let len = lazy.map_or(children.len() as u64, |l| l.len);
                loops.push(Loop { at: item, before, len });
                before += len;
            } else if item == list || drawing.look_of(item).is_none() {
                walk.extend(children.iter().rev());
            }
        }
        self.by_section = loops.iter().any(|l| items.can_have_headings(plans, l.at))
            && loops.iter().all(|l| items.counts_sections(plans, l.at));
    }

    fn number_sections(&mut self, cx: &mut Cx, items: &mut Items) {
        let Places { found, loops, views, .. } = self;
        for (l, &Loop { at, len, .. }) in loops.iter().enumerate() {
            let built = items.children(at).len();
            let mut k = 0;
            while k < built {
                let mut to = items.row_index(items.children(at)[k]);
                let mut rows = match items.heading_before(cx, at, to) {
                    Some(h) => to - h.index - 1 + u64::from(h.after),
                    None => rows_behind(cx, items, &loops[..l]) + to,
                };
                let mut open = found.len();
                while k < built && items.row_index(items.children(at)[k]) == to {
                    items.row_views(cx.document, items.children(at)[k], views);
                    k += 1;
                    to += 1;
                    let mut is_counted = views.is_empty();
                    rows += u64::from(is_counted);
                    for &(item, is_heading) in &*views {
                        if is_heading {
                            close(&mut found[open..], rows);
                            open = found.len();
                            (rows, is_counted) = (0, false);
                            continue;
                        }
                        rows += u64::from(!is_counted);
                        is_counted = true;
                        found.push(Place { item, place: rows, places: 0 });
                    }
                }
                let ahead = match items.heading_after(cx, at, to) {
                    Some(h) => h.index - to + u64::from(h.before),
                    None => len - to + rows_ahead(cx, items, &loops[l + 1..]),
                };
                close(&mut found[open..], rows + ahead);
            }
        }
    }
}

fn close(section: &mut [Place], places: u64) {
    for place in section {
        place.places = places;
    }
}

fn rows_behind(cx: &mut Cx, items: &mut Items, loops: &[Loop]) -> u64 {
    let mut rows = 0;
    for &Loop { at, len, .. } in loops.iter().rev() {
        if let Some(h) = items.heading_before(cx, at, len) {
            return rows + len - h.index - 1 + u64::from(h.after);
        }
        rows += len;
    }
    rows
}

fn rows_ahead(cx: &mut Cx, items: &mut Items, loops: &[Loop]) -> u64 {
    let mut rows = 0;
    for &Loop { at, len, .. } in loops {
        if let Some(h) = items.heading_after(cx, at, 0) {
            return rows + h.index + u64::from(h.before);
        }
        rows += len;
    }
    rows
}

impl View {
    pub(super) fn number_rows(&mut self, speech: &mut Speech) {
        let View { logic, document, slots, machine, work, items, drawing, .. } = self;
        let Some(d) = drawing else { return };
        let mut cx = Cx { document, plans: &logic.plans, program: &logic.program, machine, slots, work };
        speech.places.found.clear();
        for at in 0..speech.entries().len() {
            let Some(list) = speech.list_at(document, items, at) else { continue };
            speech.places.find_loops(items, &d.0, &logic.plans, list);
            if speech.places.by_section {
                speech.places.number_sections(&mut cx, items);
                speech.places.found.sort_unstable_by_key(|p| p.item);
            }
            speech.place_rows(items, at);
        }
        if logic.has_radios {
            speech.place_radios(&Page { document, items, drawing: &d.0, layout: &d.2 });
        }
        items.settle_headings();
    }
}
