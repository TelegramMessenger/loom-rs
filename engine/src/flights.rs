use std::rc::Rc;

use loom_page::layout::Rect;
use loom_page::motion::Flight;
use loom_page::view::{Comer, Goer};

use crate::ffi::*;

pub struct Left {
    pub port: LoomPort,
    pub goer: Goer,
    pub corner: Option<LoomPoint>,
    pub is_late: bool,
}

pub struct Came {
    pub port: LoomPort,
    pub comer: Comer,
}

pub struct Sent {
    pub from: Option<LoomPort>,
    pub to: LoomPort,
    pub name: Rc<str>,
    pub flight: Flight,
}

struct Corners<F> {
    known: Vec<(LoomPort, Option<LoomPoint>)>,
    ask: F,
}

impl<F: Fn(LoomPort) -> Option<LoomPoint>> Corners<F> {
    fn of(&mut self, port: LoomPort) -> Option<LoomPoint> {
        if let Some(known) = self.known.iter().find(|k| k.0 == port) {
            return known.1;
        }
        let corner = (self.ask)(port);
        self.known.push((port, corner));
        corner
    }
}

pub fn pair(
    came: &[Came],
    left: &mut Vec<Left>,
    now: f64,
    ask: impl Fn(LoomPort) -> Option<LoomPoint>,
    mut send: impl FnMut(Sent),
) {
    let mut corners = Corners { known: Vec::new(), ask };
    for Came { port, comer } in came {
        let found = (0..left.len()).find_map(|k| {
            let Left { port: from, goer, corner, .. } = &left[k];
            if from == port || goer.name != comer.name {
                return None;
            }
            let curve = comer.curve.or(goer.curve)?;
            let to = corners.of(*port)?;
            Some((k, curve, to, corner.or_else(|| corners.of(*from))?))
        });
        let Some((k, curve, to, corner)) = found else { continue };
        let Left { port: from, goer, corner: kept, .. } = left.remove(k);
        let place = goer.trail.at(now);
        let from_corner = Rect { x: place.x + corner.x - to.x, y: place.y + corner.y - to.y, ..place };
        send(Sent {
            from: kept.is_none().then_some(from),
            to: *port,
            name: goer.name,
            flight: Flight { item: comer.item, id: comer.id, from: from_corner, curve },
        });
    }
}
