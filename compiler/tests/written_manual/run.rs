use loom_compiler::next::keys::Press;
use loom_page::drawing::{Content, Entry};
use loom_page::motion::{CORNERS, FRAME, OFFSET, OPACITY, ROTATION, Running, SCALE, TILT};
use loom_page::pointer::*;
use loom_page::view::{Act, ON, Spoken, TOGGLE};
use loom_page::{Document, Value, json};

use crate::samples::Sample;
use crate::shown::Shown;

const MOVE_BY_THE_PAGE: [u32; 7] = [FRAME, OPACITY, OFFSET, SCALE, ROTATION, TILT, CORNERS];
const SETTINGS: [&str; 2] = ["page", "file"];

fn value(text: &str) -> Value {
    json::parse(text).unwrap_or_else(|| panic!("{text} isn't a value"))
}

fn texts(page: &Shown) -> Vec<String> {
    let drawing = page.view.drawing().unwrap();
    let looks = drawing.entries().iter().map(|entry| drawing.look(entry));
    let mut texts = Vec::new();
    for look in looks {
        if let Content::Text(text) = &look.content {
            texts.push(text.runs.iter().map(|run| &*run.text).collect());
        }
    }
    texts
}

fn control(text: &str) -> (usize, Value) {
    let (number, changed) = text.split_once(' ').unwrap();
    (number.parse().unwrap(), value(changed))
}

fn point(page: &mut Shown, pointer: Pointer) {
    page.now += 0.01;
    page.view.advance(page.now);
    page.view.pointer(&Pointer { kind: MOUSE, ..pointer });
    page.update();
}

fn presses(page: &mut Shown, places: &[(u32, f64, f64)], clicks: u32) {
    for &(action, x, y) in places {
        point(page, Pointer { action, button: LEFT, clicks, x, y, ..Pointer::default() });
    }
}

fn numbers<const N: usize>(what: &str) -> [f64; N] {
    let numbers: Vec<f64> = what.split(' ').map(|number| number.parse().unwrap()).collect();
    numbers.try_into().unwrap_or_else(|_| panic!("{what} isn't {N} numbers"))
}

fn heard(page: &Shown) -> Vec<String> {
    let entries = page.view.spoken().unwrap().entries();
    let one = |entry: &Spoken| match &*entry.value_text {
        "" if entry.flags & (TOGGLE | ON) == TOGGLE => format!("{}: not checked", entry.label),
        "" if entry.flags & TOGGLE != 0 => format!("{}: checked", entry.label),
        "" => entry.label.to_string(),
        value => format!("{}: {value}", entry.label),
    };
    entries.iter().map(one).collect()
}

fn spoken(page: &Shown, name: &str) -> Result<(u64, u32), String> {
    let entries = page.view.spoken().unwrap().entries();
    let found = entries.iter().find(|entry| &*entry.label == name);
    found.map(|entry| (entry.id, entry.part)).ok_or_else(|| format!("hears {:?}, and not {name:?}", heard(page)))
}

fn is_at(found: [f64; 4], wanted: &str) -> bool {
    let sides = found.map(|side| side.to_string());
    sides.iter().zip(wanted.split(' ')).all(|(side, wanted)| wanted == "_" || side == wanted)
}

fn plays(page: &Shown) -> bool {
    page.view.animations().moving_until() > page.now
}

fn moving(page: &Shown, text: &str) -> Option<bool> {
    let (drawing, motion) = (page.view.drawing().unwrap(), page.view.animations());
    let is_asked = |entry: &&Entry| match &drawing.look(entry).content {
        _ if text.is_empty() => true,
        Content::Text(shown) => shown.runs.iter().map(|run| &*run.text).collect::<String>() == text,
        _ => false,
    };
    let is_running =
        |run: &Running| run.end() > page.now && (!text.is_empty() || MOVE_BY_THE_PAGE.contains(&run.property));
    let is_playing = |entry: &Entry| motion.tracks(entry.item).iter().any(|track| track.end() > page.now);
    let mut asked = drawing.entries().iter().filter(is_asked).peekable();
    asked.peek()?;
    Some(asked.any(|entry| motion.runs(entry.item).iter().any(is_running) || is_playing(entry)))
}

fn plain(did: &str) -> String {
    let mut plain = did.trim_end().replace('\n', "; ").replace(')', "");
    for kind in ["String(", "Int(", "Bool(", "Double("] {
        plain = plain.replace(kind, "");
    }
    plain
}

pub fn step(page: &mut Shown, name: &str, what: &str) -> Result<(), String> {
    match name {
        "shows" if !texts(page).iter().any(|text| text == what) => {
            return Err(format!("shows {:?}, and not {what:?}", texts(page)));
        }
        "hides" if texts(page).iter().any(|text| text == what) => return Err(format!("shows {what:?}")),
        "shows" | "hides" => {}
        "tap" => page.click(what),
        "tapAt" | "menuAt" => {
            let (x, y) = what.split_once(' ').unwrap();
            let button = if name == "tapAt" { LEFT } else { RIGHT };
            page.click_with(button, x.parse().unwrap(), y.parse().unwrap());
        }
        "tapWith" => {
            let (key, place) = what.split_once(' ').unwrap();
            let [x, y] = numbers(place);
            page.click_holding(x, y, if key == "Shift" { SHIFT } else { CONTROL });
        }
        "tapTwice" => {
            let (x, y) = page.place_of(what);
            presses(page, &[(MOVE, x, y), (DOWN, x, y), (UP, x, y)], 1);
            presses(page, &[(DOWN, x, y), (UP, x, y)], 2);
        }
        "press" | "point" => {
            let (x, y) = page.place_of(what);
            presses(page, &[(MOVE, x, y), (DOWN, x, y)][..if name == "press" { 2 } else { 1 }], 1);
        }
        "pointAt" => {
            let [x, y] = numbers(what);
            page.at(MOVE, 0, x, y);
        }
        "letGo" => presses(page, &[(UP, 0.0, 0.0)], 1),
        "leave" => presses(page, &[(LEAVE, 0.0, 0.0)], 0),
        "drag" => {
            let [x, y, dx, dy] = numbers(what);
            let (half_x, half_y) = (x + dx / 2.0, y + dy / 2.0);
            let end = (x + dx, y + dy);
            let steps = [(MOVE, x, y), (DOWN, x, y), (MOVE, half_x, half_y), (MOVE, end.0, end.1), (UP, end.0, end.1)];
            presses(page, &steps, 1);
        }
        "scroll" => page.scroll(what.parse().unwrap()),
        "pinch" => page.gesture(MAGNIFY, PHASE_CHANGED, what.parse().unwrap()),
        "turn" => page.gesture(ROTATE, PHASE_CHANGED, what.parse().unwrap()),
        "keyInField" => {
            let (number, key) = what.split_once(' ').unwrap();
            let press = Press::read(key).map_err(|_| format!("no key {key}"))?;
            page.key_in_field(number.parse().unwrap(), &press.key);
        }
        "hears" if !heard(page).iter().any(|heard| heard == what) => {
            return Err(format!("hears {:?}, and not {what:?}", heard(page)));
        }
        "hears" => {}
        "readerTaps" => {
            let (id, part) = spoken(page, what)?;
            page.view.act(id, part, Act::Press);
            page.update();
        }
        "readerPicks" => {
            let (name, number) = what.rsplit_once(": ").unwrap();
            let (id, part) = spoken(page, name)?;
            page.view.act(id, part, Act::Other(number.parse().unwrap()));
            page.update();
        }
        "moves" | "rests" => match moving(page, what) {
            None => return Err(format!("no {what}")),
            Some(false) if name == "moves" => return Err("it doesn't move".into()),
            Some(true) if name == "rests" => return Err("it moves".into()),
            _ if name == "rests" && what.is_empty() && plays(page) => return Err("something plays".into()),
            _ => {}
        },
        "draws" if !page.told().contains(what) => return Err(format!("draws\n{}", page.told())),
        "draws" => {}
        "wait" => page.wait(what.parse().unwrap()),
        "key" => {
            let press = Press::read(what).map_err(|_| format!("no key {what}"))?;
            let held = if press.has_mod { CONTROL } else { 0 };
            page.key(&press.key, press.modifiers | held);
        }
        "change" => {
            let (number, changed) = control(what);
            page.change(number, changed);
        }
        "answers" => page.answer(Ok(value(what))),
        "fails" => page.answer(Err(value(what))),
        "delivers" => page.deliver(value(what)),
        "tells" => {
            let did = plain(&page.did());
            if did != what {
                return Err(format!("tells {did:?}, and not {what:?}"));
            }
        }
        "frame" => {
            let (text, frame) = what.rsplit_once(": ").unwrap();
            let found = page.frames_of(text).next().ok_or_else(|| format!("no {text}"))?;
            if !is_at(found, frame) {
                return Err(format!("{text:?} is at {found:?}, and not at {frame}"));
            }
        }
        _ => return Err(format!("no step is called {name}")),
    }
    Ok(())
}

pub fn run(sample: &Sample, document: Document) -> Option<String> {
    let given = sample.steps.iter().filter(|(name, _)| *name == "given").map(|(_, given)| *given);
    let given: Vec<(&str, Value)> =
        given.map(|given| given.split_once(' ').unwrap()).map(|(name, given)| (name, value(given))).collect();
    let mut page = Shown::open(document, &given);
    let steps = sample.steps.iter().filter(|(name, _)| !SETTINGS.contains(name) && *name != "given");
    for (name, what) in steps {
        if let Err(problem) = step(&mut page, name, what) {
            return Some(format!("{}, at `{name} {what}`: {problem}", sample.at));
        }
    }
    None
}
