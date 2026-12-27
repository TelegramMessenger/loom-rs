use std::rc::Rc;

use super::View;
use crate::PropKey;
use crate::curve::{Curve, EASE_OUT};
use crate::document::Node;
use crate::motion::{Flight, Plays, Trail};

pub struct Comer {
    pub item: u32,
    pub id: u64,
    pub name: Rc<str>,
    pub curve: Option<Curve>,
}

pub struct Goer {
    pub name: Rc<str>,
    pub trail: Trail,
    pub curve: Option<Curve>,
}

pub type Crossing = (Vec<Comer>, Vec<Goer>);

impl View {
    fn given_curve(&self) -> Option<Curve> {
        let is_given = self.plays == Plays::Everything && self.animation > 0.0;
        is_given.then(|| self.curve.as_deref().copied().unwrap_or(Curve::timed(EASE_OUT, self.animation)))
    }

    fn structural_curve(&self) -> Option<Curve> {
        let (drawing, _, layout) = &**self.drawing.as_ref()?;
        let plays = self.plays == Plays::Everything && self.restated && self.structural > 0.0;
        let only_scrolls = layout.has_scrolled() && drawing.only_scrolled();
        (plays && !only_scrolls).then(|| Curve::timed(EASE_OUT, self.structural))
    }

    fn goer(&self, at: u32, name: Rc<str>, curve: Option<Curve>) -> Option<Goer> {
        let (drawing, _, layout) = &**self.drawing.as_ref()?;
        Some(Goer { name, trail: self.animations.trail(drawing.entries(), at, drawing, layout), curve })
    }

    pub fn has_matched(&self) -> bool {
        let is_named = |n: &Node| n.prop(PropKey::MatchedGeometry).is_some();
        *self.has_matched.get_or_init(|| self.document.nodes.iter().any(is_named))
    }

    pub fn standing(&mut self) -> Vec<Goer> {
        let Some(drawing) = &self.drawing else { return Vec::new() };
        let (drawing, _, layout) = &**drawing;
        if !self.is_laid {
            self.animations.catch_up(drawing, layout, true);
        }
        let curve = self.given_curve();
        let sent_off = self.animations.sent_off();
        let stays = |&(_, name): &(u32, &Rc<str>)| !sent_off.contains(name);
        drawing.standing().filter(stays).filter_map(|(at, name)| self.goer(at, name.clone(), curve)).collect()
    }

    pub fn crossing(&self, arrives: bool) -> Crossing {
        let Some(drawing) = &self.drawing else { return Default::default() };
        let (drawing, _, layout) = &**drawing;
        let crossing = drawing.crossing(&self.items, layout, arrives);
        let level = self.given_curve().or_else(|| self.structural_curve());
        let plays = arrives || self.plays == Plays::Everything && self.restated;
        let comer = |(item, name)| {
            let own = drawing.animated(item).and_then(|a| a.curve);
            Comer { item, id: self.items.id(item), name, curve: own.or(level) }
        };
        let comes = crossing.comes.into_iter().filter(|_| plays).map(comer).collect();
        let goes = crossing.goes.into_iter().filter_map(|(at, name)| self.goer(at, name, level)).collect();
        (comes, goes)
    }

    pub fn send_off(&mut self, name: Rc<str>) {
        self.animations.send_off(name);
    }

    pub fn fly(&mut self, flight: Flight) {
        self.animations.expect(flight);
    }

    pub fn forget_flights(&mut self) {
        self.animations.forget_flights();
    }

    pub fn flying_until(&self) -> f64 {
        self.animations.flying_until()
    }
}
