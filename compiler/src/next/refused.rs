use super::mistake::Mistake;
use super::place::Place;
use super::table;

pub fn word(place: Place, name: &str) -> Mistake {
    let message = match name {
        "state in a component" => "Only the page can have a state",
        "a component inside itself" => "A component can't stand inside itself",
        "code behind" => "A component can't have an `extern` of its own",
        "on change" => "`on change` hears only a state that follows a source",
        _ => return Mistake::error(place, format!("`{name}` isn't in the language")),
    };
    Mistake::error(place, message)
}

pub fn external(place: Place, kind: &str) -> Option<Mistake> {
    let name = format!("extern {kind}");
    table::word(&name).is_none().then(|| word(place, &name))
}
