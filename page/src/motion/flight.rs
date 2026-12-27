use std::rc::Rc;

use super::{
    Animations, Changes, Content, Curve, Drawing, Entry, FRAME, Layout, NO_ITEM, Rect, Running, SCROLL_ACROSS, Track,
    from_start, moved, read, runs_of, start_of, whole,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    pub item: u32,
    pub id: u64,
    pub from: Rect,
    pub curve: Curve,
}

#[derive(Default)]
pub(super) struct Flights {
    sent_off: Vec<Rc<str>>,
    coming: Vec<Flight>,
    matched: Vec<(Rc<str>, u64, Rect)>,
    flying: Vec<u64>,
}

#[derive(Default)]
pub struct Trail {
    steps: Vec<Step>,
}

struct Step {
    frame: Rect,
    runs: Vec<Running>,
    tracks: Vec<Track>,
    scrolled: (f64, f64),
    from_right: bool,
}

impl Trail {
    pub fn at(&self, now: f64) -> Rect {
        let mut place = Rect::default();
        let (mut x, mut y) = (0.0, 0.0);
        for step in self.steps.iter().rev() {
            let frame = moved(step.runs.iter(), &step.tracks, step.frame, now);
            place = Rect { x: x + frame.x, y: y + frame.y, ..frame };
            x = if step.from_right { place.x + place.width } else { place.x } - step.scrolled.0;
            y = place.y - step.scrolled.1;
        }
        place
    }
}

fn scrolled(drawing: &Drawing, entry: &Entry, position: impl Fn(u32) -> Option<f64>) -> (f64, f64) {
    let Content::Scroll(s) = &drawing.look(entry).content else { return (0.0, 0.0) };
    let at = position(entry.item).unwrap_or(0.0);
    if s.flags & SCROLL_ACROSS != 0 { (at, 0.0) } else { (0.0, at) }
}

impl Animations {
    pub fn trail(&self, entries: &[Entry], at: u32, drawing: &Drawing, layout: &Layout) -> Trail {
        let mut steps = Vec::new();
        let mut at = at;
        while at != NO_ITEM {
            let entry = &entries[at as usize];
            let item = entry.item;
            let sent = self.sent.get(item as usize).and_then(Option::as_ref).filter(|s| s.id == entry.id);
            let is_frame = |property: u32| sent.is_some() && property == FRAME;
            let frame = sent.map_or_else(
                || from_start(layout, entries, entry),
                |s| {
                    let [x, y, width, height] = read(&s.values, 0, 4);
                    Rect { x, y, width, height }
                },
            );
            steps.push(Step {
                frame,
                runs: runs_of(&self.runs, item).iter().filter(|r| is_frame(r.property)).copied().collect(),
                tracks: self.tracks(item).iter().filter(|t| is_frame(t.property)).cloned().collect(),
                scrolled: scrolled(drawing, entry, |item| layout.position_before(item)),
                from_right: layout.right_to_left(item),
            });
            at = entry.parent;
        }
        Trail { steps }
    }

    pub fn flying_until(&self) -> f64 {
        let Some(flights) = &self.flights else { return f64::NEG_INFINITY };
        let flies = |r: &&Running| r.property == FRAME && flights.flying.contains(&r.owner);
        self.runs.iter().filter(flies).map(Running::end).fold(f64::NEG_INFINITY, f64::max)
    }

    pub fn send_off(&mut self, name: Rc<str>) {
        self.flights.get_or_insert_default().sent_off.push(name);
    }

    pub fn sent_off(&self) -> &[Rc<str>] {
        self.flights.as_ref().map_or(&[], |f| &f.sent_off)
    }

    pub fn expect(&mut self, flight: Flight) {
        self.flights.get_or_insert_default().coming.push(flight);
    }

    pub fn forget_flights(&mut self) {
        if let Some(flights) = &mut self.flights {
            flights.sent_off.clear();
            flights.coming.clear();
        }
    }

    pub(super) fn take_coming(&mut self, now: f64) -> Vec<Flight> {
        self.forget_landed(now);
        let Some(flights) = &mut self.flights else { return Vec::new() };
        flights.sent_off.clear();
        flights.matched.clear();
        std::mem::take(&mut flights.coming)
    }

    pub(super) fn note_matched(&mut self, name: &Rc<str>, id: u64, place: Rect) {
        self.flights.get_or_insert_default().matched.push((name.clone(), id, place));
    }

    pub(super) fn take_matched(&mut self, name: &str) -> Option<(u64, Rect)> {
        let matched = &mut self.flights.as_mut()?.matched;
        let (_, id, place) = matched.swap_remove(matched.iter().position(|m| *m.0 == *name)?);
        Some((id, place))
    }

    pub(super) fn fly_on(&mut self, before: u64, id: u64) {
        if let Some(flights) = &mut self.flights
            && flights.flying.contains(&before)
        {
            flights.flying.push(id);
        }
    }

    pub(super) fn forget_landed(&mut self, now: f64) {
        let Some(flights) = &mut self.flights else { return };
        let runs = &self.runs;
        flights.flying.retain(|id| runs.iter().any(|r| r.property == FRAME && r.owner == *id && r.end() > now));
        if flights.flying.is_empty() && flights.coming.is_empty() {
            self.flights = None;
        }
    }

    fn final_place(entries: &[Entry], at: u32, c: &Changes) -> Rect {
        let entry = &entries[at as usize];
        let frame = from_start(c.layout, entries, entry);
        let (x, y) = Animations::final_corner(entries, entry.parent, c);
        Rect { x: x + frame.x, y: y + frame.y, ..frame }
    }

    fn final_corner(entries: &[Entry], parent: u32, c: &Changes) -> (f64, f64) {
        if parent == NO_ITEM {
            return (0.0, 0.0);
        }
        let around = Animations::final_place(entries, parent, c);
        let entry = &entries[parent as usize];
        let (x, y) = scrolled(c.drawing, entry, |item| c.layout.position(item));
        (start_of(c.layout, entry, around) - x, around.y - y)
    }

    pub(super) fn fly(&mut self, c: &Changes, entry: &Entry, old: Rect, curve: Curve) {
        let entries = c.drawing.entries();
        let frame = from_start(c.layout, entries, entry);
        let (x, y) = Animations::final_corner(entries, entry.parent, c);
        let run = Running {
            id: 0,
            item: entry.item,
            owner: entry.id,
            property: FRAME,
            components: whole(FRAME),
            from: [old.x - x, old.y - y, old.width, old.height],
            to: [frame.x, frame.y, frame.width, frame.height],
            start: c.now,
            curve,
            dead: false,
        };
        self.start(run, c.now);
    }

    pub(super) fn come_in(&mut self, c: &Changes, flight: &Flight) {
        let Some(position) = c.drawing.position(flight.item, flight.id) else { return };
        let entry = &c.drawing.entries()[position as usize];
        if c.drawing.leaving(entry) {
            return;
        }
        self.fly(c, entry, flight.from, flight.curve);
        self.flights.get_or_insert_default().flying.push(entry.id);
        self.changed.push(position);
    }
}
